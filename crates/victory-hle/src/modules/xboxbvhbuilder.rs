//! `XboxBvhBuilder.dll`: opt-in CPU-side no-op stub (`VICTORY_BVH_STUB=1`) for
//! GPUs without hardware ray tracing (e.g. AMD RX 580 Polaris) when
//! `VICTORY_BVH_BUILDER` is off.
//!
//! Normally `victory-gpu` already drops `XboxBvhBuilder.dll`'s spilled compute
//! dispatches when `VICTORY_BVH_BUILDER` is unset, but the console DLL still
//! compiles ~35 compute pipelines at startup, executes CPU BVH batching, writes
//! descriptors and barriers into command lists every frame, and requests large
//! BLAS/TLAS/scratch allocations via `GetRaytracingAccelerationStructurePrebuildInfo`.
//!
//! Enabling `VICTORY_BVH_STUB=1` intercepts all 7 imports of `XboxBvhBuilder.dll`
//! at the HLE layer so the DLL never loads, startup skips those 35 pipelines,
//! per-frame BVH recording is a zero-cost no-op, and dynamic BVH prebuild
//! allocations shrink to minimal 256-byte D3D12-aligned placeholders.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{HleExport, HleModule};

const OBJECT_BYTES: usize = 0x18;
const MIN_BVH_BYTES: u64 = 256;
const S_OK: i32 = 0;

static BUILD_CALLS: AtomicU64 = AtomicU64::new(0);
static REHYDRATE_CALLS: AtomicU64 = AtomicU64::new(0);
static COPY_CALLS: AtomicU64 = AtomicU64::new(0);
static PREBUILD_CALLS: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PrebuildInfo {
    result_data_max_size: u64,
    scratch_data_size: u64,
    update_scratch_data_size: u64,
}

/// Active when `VICTORY_BVH_STUB=1` and `VICTORY_BVH_BUILDER` is not `"1"`.
pub(crate) fn serving() -> bool {
    let stub = std::env::var_os("VICTORY_BVH_STUB").is_some_and(|v| v == "1");
    let builder = std::env::var_os("VICTORY_BVH_BUILDER").is_some_and(|v| v == "1");
    stub && !builder
}

extern "system" fn bvh_ctor(this: *mut c_void, _device: *mut c_void, _flag: u8) -> *mut c_void {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tracing::info!(
            min_bvh_bytes = MIN_BVH_BYTES,
            "XboxBvhBuilder: HLE no-op stub active (VICTORY_BVH_STUB=1); skipping CPU BVH recording and 35 builder pipelines"
        );
    });
    if !this.is_null() {
        // SAFETY: title allocates 0x18 bytes before calling the constructor
        // (verified at `game_scarlett_master.exe` +0x2479430).
        unsafe {
            std::ptr::write_bytes(this.cast::<u8>(), 0, OBJECT_BYTES);
        }
    }
    this
}

extern "system" fn bvh_dtor(_this: *mut c_void) {}

extern "system" fn bvh_build_batched_2x(
    _this: *mut c_void,
    _list: *mut c_void,
    count: u32,
    _descs: *const c_void,
) {
    BUILD_CALLS.fetch_add(u64::from(count.max(1)), Ordering::Relaxed);
}

extern "system" fn bvh_copy(
    _this: *mut c_void,
    _list: *mut c_void,
    _dst: u64,
    _src: u64,
    _mode: u32,
) {
    COPY_CALLS.fetch_add(1, Ordering::Relaxed);
}

extern "system" fn bvh_prebuild_info(
    _this: *mut c_void,
    _inputs: *const c_void,
    _stream: *const c_void,
    out: *mut PrebuildInfo,
) {
    PREBUILD_CALLS.fetch_add(1, Ordering::Relaxed);
    if !out.is_null() {
        // SAFETY: caller provides a writable `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO`.
        unsafe {
            out.write(PrebuildInfo {
                result_data_max_size: MIN_BVH_BYTES,
                scratch_data_size: MIN_BVH_BYTES,
                update_scratch_data_size: MIN_BVH_BYTES,
            });
        }
    }
}

extern "system" fn bvh_rehydrate_batched_2x(
    _this: *mut c_void,
    _list: *mut c_void,
    count: u32,
    _descs: *const c_void,
    _src_addrs: *const u64,
) -> i32 {
    REHYDRATE_CALLS.fetch_add(u64::from(count.max(1)), Ordering::Relaxed);
    S_OK
}

extern "system" fn bvh_set_64bit_morton(_this: *mut c_void, _enable: u8) {}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "xboxbvhbuilder",
        dlls: &["xboxbvhbuilder.dll"],
        exports: vec![
            HleExport {
                name: "??0XboxBvhBuilder@@QEAA@PEAUID3D12Device11@@_N@Z",
                address: bvh_ctor as *const () as usize,
            },
            HleExport {
                name: "??1XboxBvhBuilder@@QEAA@XZ",
                address: bvh_dtor as *const () as usize,
            },
            HleExport {
                name: "?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z",
                address: bvh_build_batched_2x as *const () as usize,
            },
            HleExport {
                name: "?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@_K1W4D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE@@@Z",
                address: bvh_copy as *const () as usize,
            },
            HleExport {
                name: "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@QEAAXPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS@@PEBUD3D12XBOX_XDXR_STREAM_DESC@@PEAUD3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO@@@Z",
                address: bvh_prebuild_info as *const () as usize,
            },
            HleExport {
                name: "?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@PEB_K@Z",
                address: bvh_rehydrate_batched_2x as *const () as usize,
            },
            HleExport {
                name: "?Set64BitMortonCodes@XboxBvhBuilder@@QEAAX_N@Z",
                address: bvh_set_64bit_morton as *const () as usize,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_exports_all_seven_xbox_bvh_symbols() {
        let m = module();
        assert!(m.serves("XboxBvhBuilder.dll"));
        assert_eq!(m.exports.len(), 7);
        assert!(m.exports.iter().all(|e| e.address != 0));
    }

    #[test]
    fn ctor_zeroes_object_and_returns_this() {
        let mut buf = [0xAAu8; OBJECT_BYTES];
        let ret = bvh_ctor(buf.as_mut_ptr().cast(), std::ptr::null_mut(), 0);
        assert_eq!(ret, buf.as_mut_ptr().cast());
        assert_eq!(buf, [0u8; OBJECT_BYTES]);
        bvh_dtor(ret);
    }

    #[test]
    fn prebuild_writes_256_byte_aligned_minimums_and_rehydrate_returns_ok() {
        let mut info = PrebuildInfo {
            result_data_max_size: 0,
            scratch_data_size: 0,
            update_scratch_data_size: 0,
        };
        bvh_prebuild_info(
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            &raw mut info,
        );
        assert_eq!(
            info,
            PrebuildInfo {
                result_data_max_size: MIN_BVH_BYTES,
                scratch_data_size: MIN_BVH_BYTES,
                update_scratch_data_size: MIN_BVH_BYTES,
            }
        );
        assert_eq!(
            bvh_rehydrate_batched_2x(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                4,
                std::ptr::null(),
                std::ptr::null(),
            ),
            S_OK
        );
    }
}
