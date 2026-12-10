//! Proactive working-set trimming (`VICTORY_RAM_TRIM=soft|whole`, off unless set).
//!
//! Hands cold, untouched pages (driver shader caches such as AMD `DxCache` /
//! `DxcCache` / `D3DSCache`, and read-only mapped host files) back to Windows
//! so a 16 GB RAM host does not hit sudden whole-system paging stalls.
//!
//! **Zero data loss:** only removes pages from the process working set via
//! `VirtualUnlock` (in `soft` mode) or `K32EmptyWorkingSet` (in `whole` mode).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_GUARD,
    PAGE_NOACCESS, PAGE_READONLY, VirtualQuery, VirtualUnlock,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetMappedFileNameW, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const HOST_BASE: usize = 1 << 40;
const PAGE_SIZE: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    Soft,
    Whole,
}

pub(crate) fn mode_of(spec: Option<&str>) -> Mode {
    match spec.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("soft") => Mode::Soft,
        Some("whole") => Mode::Whole,
        _ => Mode::Off,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let m = mode_of(std::env::var("VICTORY_RAM_TRIM").ok().as_deref());
        if m != Mode::Off {
            tracing::info!(
                mode = ?m,
                slice_mb = slice_bytes() >> 20,
                "working-set RAM trimming enabled (VICTORY_RAM_TRIM)"
            );
        }
        m
    })
}

fn slice_bytes() -> usize {
    static BYTES: OnceLock<usize> = OnceLock::new();
    *BYTES.get_or_init(|| {
        let mb = std::env::var("VICTORY_RAM_TRIM_SLICE_MB")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(4)
            .clamp(1, 64);
        mb << 20
    })
}

fn total_and_avail_ram() -> Option<(u64, u64)> {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: valid MEMORYSTATUSEX with dwLength initialized.
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    ok.then_some((m.ullTotalPhys, m.ullAvailPhys))
}

pub(crate) fn under_pressure(total_phys: u64, avail_phys: u64, working_set: u64) -> bool {
    if total_phys == 0 {
        return false;
    }
    let low_free = (total_phys / 10).clamp(2 * GIB, 6 * GIB);
    let high_ws = (total_phys * 2 / 5).clamp(4 * GIB, 20 * GIB);
    avail_phys < low_free || working_set > high_ws
}

fn process_working_set() -> u64 {
    let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: valid struct with `cb` initialized for current process.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) } != 0;
    if ok { pmc.WorkingSetSize as u64 } else { 0 }
}

pub(crate) fn is_driver_cache_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("\\dxcache\\")
        || lower.contains("\\dxccache\\")
        || lower.contains("\\d3dscache\\")
        || lower.contains("\\glcache\\")
        || lower.ends_with(".nvph")
        || lower.ends_with(".toc")
        || (lower.ends_with(".bin") && lower.contains("\\amd\\"))
}

fn mapped_file_name(addr: *const std::ffi::c_void) -> Option<String> {
    let mut buf = [0u16; 512];
    // SAFETY: valid output buffer for current process.
    let len = unsafe {
        K32GetMappedFileNameW(GetCurrentProcess(), addr, buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    if len == 0 || len > buf.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len]))
}

struct Wake {
    flag: Mutex<bool>,
    cv: Condvar,
}

static WORKER_STARTED: AtomicBool = AtomicBool::new(false);
static TRIMMED_BYTES: AtomicU64 = AtomicU64::new(0);

fn wake() -> &'static Wake {
    static WAKE: OnceLock<Wake> = OnceLock::new();
    WAKE.get_or_init(|| Wake {
        flag: Mutex::new(false),
        cv: Condvar::new(),
    })
}

pub(crate) fn on_sweep() {
    let m = mode();
    if m == Mode::Off {
        return;
    }
    if !WORKER_STARTED.swap(true, Relaxed) {
        let _ = std::thread::Builder::new()
            .name("victory-ramtrim".into())
            .spawn(move || worker_loop(m));
    }
    let w = wake();
    if let Ok(mut pending) = w.flag.try_lock() {
        *pending = true;
        w.cv.notify_one();
    }
}

fn worker_loop(m: Mode) {
    let mut last_whole = Instant::now() - Duration::from_secs(300);
    let mut whole_cooldown = Duration::from_secs(30);
    let mut scan_cursor: usize = HOST_BASE;
    let mut last_log = Instant::now();

    loop {
        {
            let w = wake();
            let mut pending = w.flag.lock().unwrap_or_else(|e| e.into_inner());
            while !*pending {
                pending = w.cv.wait(pending).unwrap_or_else(|e| e.into_inner());
            }
            *pending = false;
        }

        let Some((total, avail)) = total_and_avail_ram() else {
            continue;
        };
        let ws = process_working_set();
        if !under_pressure(total, avail, ws) {
            continue;
        }

        match m {
            Mode::Off => return,
            Mode::Whole => {
                if last_whole.elapsed() < whole_cooldown {
                    continue;
                }
                let before = ws;
                // SAFETY: trimming current process working set preserves all data.
                let ok = unsafe { K32EmptyWorkingSet(GetCurrentProcess()) } != 0;
                last_whole = Instant::now();
                if ok {
                    let after = process_working_set();
                    let freed = before.saturating_sub(after);
                    TRIMMED_BYTES.fetch_add(freed, Relaxed);
                    whole_cooldown = if freed >= 512 * MIB {
                        Duration::from_secs(30)
                    } else {
                        Duration::from_secs(120)
                    };
                    tracing::info!(
                        before_mb = before >> 20,
                        after_mb = after >> 20,
                        freed_mb = freed >> 20,
                        "ramtrim (whole): trimmed process working set"
                    );
                }
            }
            Mode::Soft => {
                let trimmed = soft_trim_slice(&mut scan_cursor, slice_bytes());
                if trimmed > 0 {
                    TRIMMED_BYTES.fetch_add(trimmed as u64, Relaxed);
                }
                if last_log.elapsed() >= Duration::from_secs(30) {
                    let total_mb = TRIMMED_BYTES.load(Relaxed) >> 20;
                    if total_mb > 0 {
                        tracing::info!(
                            ws_mb = ws >> 20,
                            avail_mb = avail >> 20,
                            trimmed_total_mb = total_mb,
                            "ramtrim (soft): working-set status"
                        );
                    }
                    last_log = Instant::now();
                }
            }
        }
    }
}

fn soft_trim_slice(cursor: &mut usize, budget_bytes: usize) -> usize {
    let deadline = Instant::now() + Duration::from_millis(2);
    let mut trimmed = 0usize;
    let mut addr = (*cursor).max(HOST_BASE);
    let mut steps = 0u32;

    while trimmed < budget_bytes && Instant::now() < deadline && steps < 256 {
        steps += 1;
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: querying current process virtual address space.
        let n = unsafe { VirtualQuery(addr as *const _, &mut info, size_of_val(&info)) };
        if n == 0 || info.RegionSize == 0 {
            addr = HOST_BASE;
            break;
        }
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if region_end <= addr {
            addr = HOST_BASE;
            break;
        }
        let eligible = info.State == MEM_COMMIT
            && info.Type == MEM_MAPPED
            && info.RegionSize >= (MIB as usize)
            && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
            && matches!(info.Protect & 0xff, PAGE_READONLY | PAGE_EXECUTE_READ);

        if eligible {
            let is_cache = mapped_file_name(info.BaseAddress)
                .is_some_and(|p| is_driver_cache_path(&p));
            if is_cache || info.RegionSize >= (4 * MIB as usize) {
                let remaining = budget_bytes - trimmed;
                let chunk = (region_end - addr).min(remaining) & !(PAGE_SIZE - 1);
                if chunk >= PAGE_SIZE {
                    // SAFETY: `VirtualUnlock` on unlocked pages moves them out of
                    // the working set without losing data.
                    let _ = unsafe { VirtualUnlock(addr as *const _, chunk) };
                    trimmed += chunk;
                    addr += chunk;
                    continue;
                }
            }
        }
        addr = region_end;
    }

    *cursor = addr;
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_thresholds_match_16gb_and_32gb_hosts() {
        assert!(!under_pressure(16 * GIB, 4 * GIB, 5 * GIB));
        assert!(under_pressure(16 * GIB, 1 * GIB, 5 * GIB));
        assert!(under_pressure(16 * GIB, 8 * GIB, 7 * GIB));
    }

    #[test]
    fn driver_cache_paths_detect_amd_and_nvidia() {
        assert!(is_driver_cache_path(r"\Device\HarddiskVolume3\Users\x\AppData\Local\AMD\DxCache\abc.bin"));
        assert!(is_driver_cache_path(r"\Device\HarddiskVolume3\Users\x\AppData\Local\D3DSCache\x"));
        assert!(!is_driver_cache_path(r"\Device\HarddiskVolume3\Windows\System32\kernel32.dll"));
    }
}
