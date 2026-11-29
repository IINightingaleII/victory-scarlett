//! Zero-copy in-place placement for `< 4 GiB` (`ADDRESS_32BIT`) graphics and
//! constant arenas (`VICTORY_PORT_CONSTANTS`, default on; `0` disables).
//!
//! Large `< 4 GiB` placeholder reservations backed by medium (`16..=384 MiB`)
//! `SEC_COMMIT` physical-page sections are coalesced in `xmem` into one
//! contiguous section run and opened once via `OpenExistingHeapFromFileMapping`
//! (`PlaceKind::Port`). Shaders read and write the arena directly in place with
//! zero CPU refresh copies, zero card twins, and zero GPU readback scans.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const K64: u64 = 64 << 10;

/// Whether zero-copy in-place placement for 32-bit graphics arenas is enabled
/// (`VICTORY_PORT_CONSTANTS`, default `1`; set `0` to fall back cleanly).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PORT_CONSTANTS").is_none_or(|v| v != "0"))
}

static HAS_RESERVATIONS: AtomicBool = AtomicBool::new(false);
static RESERVATIONS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// Registers a `< 4 GiB` (`ADDRESS_32BIT`) placeholder reservation for zero-copy
/// port placement once its physical pages are mapped.
pub fn port_reservation(at: u64, len: u64) {
    if !on() || len == 0 || at >= (1u64 << 32) {
        return;
    }
    let end = at.saturating_add(len);
    {
        let mut res = RESERVATIONS.lock().unwrap_or_else(|e| e.into_inner());
        res.retain(|&(r_at, r_len)| r_at >= end || at >= r_at.saturating_add(r_len));
        res.push((at, len));
        HAS_RESERVATIONS.store(true, Ordering::Release);
    }
    tracing::info!(
        at = format_args!("{at:#x}"),
        mb = len >> 20,
        "registered 32-bit graphics reservation for zero-copy port placement"
    );
}

/// Forgets any tracked `< 4 GiB` reservations overlapping `[at, at + len)`.
pub fn port_forget(at: u64, len: u64) {
    if !HAS_RESERVATIONS.load(Ordering::Acquire) || len == 0 || at >= (1u64 << 32) {
        return;
    }
    let end = at.saturating_add(len);
    let mut res = RESERVATIONS.lock().unwrap_or_else(|e| e.into_inner());
    res.retain(|&(r_at, r_len)| r_at >= end || at >= r_at.saturating_add(r_len));
    HAS_RESERVATIONS.store(!res.is_empty(), Ordering::Release);
}

fn contains_in(reservations: &[(u64, u64)], at: u64, bytes: u64) -> bool {
    let Some(end) = at.checked_add(bytes) else {
        return false;
    };
    reservations
        .iter()
        .any(|&(r_at, r_len)| r_at <= at && end <= r_at.saturating_add(r_len))
}

fn inside_reservation(at: u64, bytes: u64) -> bool {
    if !HAS_RESERVATIONS.load(Ordering::Acquire) {
        return false;
    }
    let res = RESERVATIONS.lock().unwrap_or_else(|e| e.into_inner());
    contains_in(&res, at, bytes)
}

/// Atomic telemetry for `PlaceKind::Port`:
/// 0..4 = buffers, buffer_bytes, windows, window_bytes;
/// 4..7 = turned_down, refused, let_go.
static STATS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// Number of currently live `PlaceKind::Port` buffers and windows.
pub(crate) fn active_count() -> u64 {
    STATS[0].load(Ordering::Relaxed) + STATS[2].load(Ordering::Relaxed)
}

/// Records that a `PlaceKind::Port` shadow was dropped.
pub(crate) fn gone(window: bool, bytes: u64) {
    let slot = if window { 2 } else { 0 };
    STATS[slot].fetch_sub(1, Ordering::Relaxed);
    STATS[slot + 1].fetch_sub(bytes, Ordering::Relaxed);
}

/// Records `n` port shadows evicted on unmap/free.
pub(crate) fn note_let_go(n: u64) {
    STATS[6].fetch_add(n, Ordering::Relaxed);
}

/// Periodic status log for active port-heap placements (at most once every 10s).
pub(crate) fn say() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    if !on() {
        return;
    }
    let buffers = STATS[0].load(Ordering::Relaxed);
    let windows = STATS[2].load(Ordering::Relaxed);
    if buffers + windows == 0 {
        return;
    }
    let now = crate::host::now_ms();
    let last = LAST.load(Ordering::Relaxed);
    if now < last + 10_000
        || LAST
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    tracing::info!(
        "port constants in place (VICTORY_PORT_CONSTANTS=1): {} title buffers {} MB, {} windows {} MB (no copy, no refresh, no card send/fetch); \
         turned down: {}, refused by host: {}, let go: {}",
        buffers,
        STATS[1].load(Ordering::Relaxed) >> 20,
        windows,
        STATS[3].load(Ordering::Relaxed) >> 20,
        STATS[4].load(Ordering::Relaxed),
        STATS[5].load(Ordering::Relaxed),
        STATS[6].load(Ordering::Relaxed),
    );
}

/// Places `[start, start + len)` directly over its `< 4 GiB` physical-page
/// section heap (`PlaceKind::Port`) when it lies inside a registered 32-bit
/// graphics reservation and forms a contiguous section run.
pub(crate) fn place_for(start: u64, len: u64, window: bool) -> Option<crate::inplace::Placed> {
    if !on() || start >= (1u64 << 32) || !HAS_RESERVATIONS.load(Ordering::Acquire) {
        return None;
    }
    let at = start & !(K64 - 1);
    let bytes = start.checked_add(len.max(1))?.next_multiple_of(K64) - at;
    if !inside_reservation(at, bytes) {
        return None;
    }
    if crate::inplace::is_churned_range(at, bytes) {
        STATS[4].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let host = crate::host::host()?;
    match crate::inplace::place_port(&host.device, start, len) {
        Ok(Some(placed)) => {
            crate::inplace::mark_port_blocks(at, bytes);
            let slot = if window { 2 } else { 0 };
            STATS[slot].fetch_add(1, Ordering::Relaxed);
            STATS[slot + 1].fetch_add(len, Ordering::Relaxed);
            if !window && len >= (1 << 20) {
                tracing::info!(
                    start = format_args!("{start:#x}"),
                    mb = len >> 20,
                    "32-bit arena buffer placed zero-copy in port heap"
                );
            }
            say();
            Some(placed)
        }
        Ok(None) => {
            STATS[4].fetch_add(1, Ordering::Relaxed);
            None
        }
        Err(e) => {
            if STATS[5].fetch_add(1, Ordering::Relaxed) < 8 {
                tracing::warn!(
                    start = format_args!("{start:#x}"),
                    len,
                    error = %e,
                    "32-bit arena memory not opened in port heap: falling back"
                );
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Graphics::Direct3D12::ID3D12Device13;
    use windows::core::Interface;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Memory as mem;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    #[test]
    fn reservation_filter_accepts_enclosed_32bit_spans_only() {
        let reservations = [(0x1000_0000u64, 0x0200_0000u64)];
        assert!(contains_in(&reservations, 0x1000_0000, 0x0100_0000));
        assert!(contains_in(&reservations, 0x1080_0000, 0x0180_0000));
        assert!(!contains_in(&reservations, 0x0fff_0000, 0x0002_0000));
        assert!(!contains_in(&reservations, 0x1100_0000, 0x0101_0000));
        assert!(!contains_in(&reservations, 0x1_0000_0000, K64));
    }

    #[test]
    fn hardware_port_section_reads_and_uav_writes_zero_copy() {
        let Some(device) = crate::inplace::tests::hardware_adapter_device() else {
            eprintln!("no hardware D3D12 adapter present: skipping hardware port test");
            return;
        };
        if device.cast::<ID3D12Device13>().is_err() {
            eprintln!("no ID3D12Device13 on hardware adapter: skipping hardware port test");
            return;
        }
        const PAGES: usize = 8;
        const SIZE: usize = PAGES * K64 as usize;

        // SAFETY: self-contained section, placeholder, and D3D12 hardware test resources cleaned up below.
        unsafe {
            let handle = mem::CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                mem::PAGE_READWRITE | mem::SEC_COMMIT,
                0,
                SIZE as u32,
                std::ptr::null(),
            );
            assert!(!handle.is_null(), "CreateFileMappingW SEC_COMMIT failed");

            let process = GetCurrentProcess();
            let mut req = mem::MEM_ADDRESS_REQUIREMENTS {
                LowestStartingAddress: std::ptr::null_mut(),
                HighestEndingAddress: (u32::MAX as usize) as *mut c_void,
                Alignment: 0,
            };
            let mut param = mem::MEM_EXTENDED_PARAMETER::default();
            param.Anonymous1._bitfield = mem::MemExtendedParameterAddressRequirements as u64;
            param.Anonymous2.Pointer = (&raw mut req).cast();
            let low_base = mem::VirtualAlloc2(
                process,
                std::ptr::null(),
                SIZE,
                mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER,
                mem::PAGE_NOACCESS,
                &mut param,
                1,
            );
            let base = if !low_base.is_null() && (low_base as usize) < (1usize << 32) {
                low_base.cast::<u8>()
            } else {
                if !low_base.is_null() {
                    mem::VirtualFree(low_base, 0, mem::MEM_RELEASE);
                }
                mem::VirtualAlloc2(
                    process,
                    std::ptr::null(),
                    SIZE,
                    mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER,
                    mem::PAGE_NOACCESS,
                    std::ptr::null_mut(),
                    0,
                )
                .cast::<u8>()
            };
            assert!(!base.is_null(), "placeholder reservation failed");
            let view = mem::MapViewOfFile3(
                handle,
                process,
                base.cast(),
                0,
                SIZE,
                mem::MEM_REPLACE_PLACEHOLDER,
                mem::PAGE_READWRITE,
                std::ptr::null_mut(),
                0,
            );
            assert!(!view.Value.is_null(), "MapViewOfFile3 failed");

            crate::inplace::title_memory_section(handle as usize, SIZE as u64, true);
            crate::inplace::title_memory_view(base as usize, SIZE, handle as usize, 0);
            if (base as usize) < (1usize << 32) {
                port_reservation(base as u64, SIZE as u64);
                assert!(inside_reservation(base as u64, SIZE as u64));
            }

            let offset = 2 * K64 + 0x100;
            let len = K64;
            let placed = crate::inplace::place_port(&device, base as u64 + offset, len)
                .expect("place_port succeeded")
                .expect("contiguous run placed in port heap");
            assert_eq!(placed.kind, crate::inplace::PlaceKind::Port);
            assert_eq!(placed.bias, 0x100);

            // CPU writes two u32 operands at [0, 4] of the sub-range; compute shader stores sum at [8].
            let words = base.add(offset as usize).cast::<u32>();
            words.add(0).write_volatile(17);
            words.add(1).write_volatile(25);
            words.add(2).write_volatile(0);

            let mut rig = crate::inplace::Rig::new(&device).expect("create rig");
            rig.shade(placed.gpu).expect("compute UAV shader reads CPU inputs and writes sum");
            assert_eq!(words.add(2).read_volatile(), 42, "CPU must observe zero-copy GPU UAV write immediately");
            assert!(device.GetDeviceRemovedReason().is_ok());

            drop(rig);
            drop(placed);
            if (base as usize) < (1usize << 32) {
                port_forget(base as u64, SIZE as u64);
            }
            crate::inplace::views_gone(base as usize, SIZE);
            crate::inplace::title_memory_section_gone(handle as usize);
            mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER);
            CloseHandle(handle);
            mem::VirtualFree(base.cast(), 0, mem::MEM_RELEASE);
        }
    }
}
