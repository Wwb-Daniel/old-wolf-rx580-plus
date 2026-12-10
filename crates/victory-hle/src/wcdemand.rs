//! On-demand commit for the title's write-combined graphics heap
//! (`VICTORY_WC_ON_DEMAND=1`, off by default).
//!
//! On Xbox Series, the title commits the entire write-combined heap up front
//! (`1,277 MB` on Series S, `2,199 MB` on Series X) even though much of it is
//! never touched. Reserving it without `MEM_COMMIT` and committing 64 KiB
//! chunks lazily via a Vectored Exception Handler saves hundreds of MB of
//! private commit and physical RAM on 16 GB hosts.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
    EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, MEMORY_BASIC_INFORMATION, VirtualAlloc, VirtualQuery,
};

const PAGE: usize = 4096;
/// Commit granularity on fault (64 KiB keeps fault count low while saving RAM).
const CHUNK: usize = 64 * 1024;
/// Console `XMemVirtualAlloc` signature for the main write-combined heap:
/// `(kind, flags, protection)`.
const HEAP_ASK: (u32, u64, u32) = (0x2000_3000, 0x283, 0x2404);

static RANGE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static PROTECT: AtomicU32 = AtomicU32::new(0);
static COMMITTED_BYTES: AtomicU64 = AtomicU64::new(0);
static FAULTS: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_WC_ON_DEMAND=1`.
pub fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_WC_ON_DEMAND").is_ok_and(|v| v.trim() == "1"))
}

/// Whether this `XMemVirtualAlloc` call is the write-combined heap to reserve
/// on demand (only the first matching allocation).
pub(crate) fn on_demand(base_null: bool, kind: u32, flags: u64, asked: u32) -> bool {
    base_null && wanted() && RANGE[0].load(Relaxed) == 0 && (kind, flags, asked) == HEAP_ASK
}

/// Registers the reserved write-combined heap `[base, base + len)` and installs
/// the demand-commit Vectored Exception Handler.
pub(crate) fn reserved(base: usize, len: usize, protect: u32) {
    PROTECT.store(protect, Relaxed);
    RANGE[1].store(base.saturating_add(len), Relaxed);
    RANGE[0].store(base, Relaxed);
    install_handler();
    tracing::info!(
        at = format_args!("{base:#x}"),
        mb = len >> 20,
        "write-combined heap reserved on demand (VICTORY_WC_ON_DEMAND=1)"
    );
}

fn in_range(at: usize) -> bool {
    let base = RANGE[0].load(Relaxed);
    base != 0 && base <= at && at < RANGE[1].load(Relaxed)
}

fn install_handler() {
    unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows passes a valid EXCEPTION_POINTERS during dispatch.
        let r = unsafe { &*(*info).ExceptionRecord };
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS || r.NumberParameters < 2 {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let (what, at) = (r.ExceptionInformation[0], r.ExceptionInformation[1]);
        // Only read (0) or write (1) access violations inside our WC reservation.
        if what > 1 || !in_range(at) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let page = at & !(PAGE - 1);
        // Check that this page is truly reserved (never override GPU guard/protect).
        let mut q: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(page as *const _, &mut q, size_of::<MEMORY_BASIC_INFORMATION>()) }
            == 0
            || q.State != MEM_RESERVE
        {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        // Commit up to CHUNK bytes clipped to this contiguous MEM_RESERVE run.
        let run_base = q.BaseAddress as usize;
        let run_end = run_base.saturating_add(q.RegionSize).min(RANGE[1].load(Relaxed));
        let commit_start = (at & !(CHUNK - 1)).max(run_base);
        let commit_end = commit_start.saturating_add(CHUNK).min(run_end);
        let commit_len = commit_end.saturating_sub(commit_start).max(PAGE);

        // SAFETY: reserved pages inside our heap reservation.
        if unsafe {
            VirtualAlloc(
                commit_start as *const _,
                commit_len,
                MEM_COMMIT,
                PROTECT.load(Relaxed),
            )
        }
        .is_null()
        {
            // Fallback to single page if chunk commit failed.
            if unsafe { VirtualAlloc(page as *const _, PAGE, MEM_COMMIT, PROTECT.load(Relaxed)) }
                .is_null()
            {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            COMMITTED_BYTES.fetch_add(PAGE as u64, Relaxed);
        } else {
            COMMITTED_BYTES.fetch_add(commit_len as u64, Relaxed);
        }
        FAULTS.fetch_add(1, Relaxed);
        EXCEPTION_CONTINUE_EXECUTION
    }

    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: registers our demand-commit VEH once for the process.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(handler));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_RELEASE, PAGE_READWRITE, VirtualFree};

    #[test]
    fn veh_commits_reserved_chunk_on_touch_and_leaves_rest_reserved() {
        const LEN: usize = 4 * CHUNK;
        // SAFETY: private test reservation.
        let base = unsafe { VirtualAlloc(std::ptr::null(), LEN, MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(base, 0);
        reserved(base, LEN, PAGE_READWRITE);

        let state_of = |addr: usize| {
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            unsafe { VirtualQuery(addr as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
            info.State
        };

        assert_eq!(state_of(base), MEM_RESERVE);
        assert_eq!(state_of(base + 2 * CHUNK), MEM_RESERVE);

        // Touch first chunk: VEH must commit it cleanly.
        // SAFETY: inside our reserved test region handled by VEH.
        unsafe { (base as *mut u8).write_volatile(0x5A) };
        assert_eq!(unsafe { (base as *const u8).read_volatile() }, 0x5A);
        assert_eq!(state_of(base), MEM_COMMIT);
        // Untouched chunk remains MEM_RESERVE (zero commit charge).
        assert_eq!(state_of(base + 2 * CHUNK), MEM_RESERVE);

        RANGE[0].store(0, Relaxed);
        RANGE[1].store(0, Relaxed);
        // SAFETY: releasing test reservation.
        unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
    }
}
