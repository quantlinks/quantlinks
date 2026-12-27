// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Windows Wintun dynamic backend for the Layer 3 TUN abstraction.
//!
//! The backend loads an architecture-matched `wintun.dll` at runtime, creates
//! an adapter and ring-buffer session, and maps read/write/close errors into
//! typed VPN errors. All FFI calls are isolated behind safe wrapper methods
//! with documented `SAFETY` comments.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::mem::{size_of, size_of_val};
use core::ptr;

use windows_sys::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE, WAIT_FAILED, WAIT_OBJECT_0};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_sys::core::GUID;

use crate::error::VpnError;
use crate::platform::{PlatformTun, TunPlatform};

/// Ring-buffer capacity requested from Wintun (4 MiB).
const RING_CAPACITY_BYTES: u32 = 4 * 1024 * 1024;
/// Maximum adapter name characters accepted by Wintun.
const MAX_ADAPTER_NAME_CHARS: usize = 128;

// SAFETY: WintunApi only owns an immutable module handle and immutable C
// function pointers; concurrent calls are governed by the documented Wintun
// session locking and this crate's `&mut` access to WintunSession.
unsafe impl Send for WintunApi {}
// SAFETY: Shared references to WintunApi only read the loaded module handle and
// immutable function pointers; mutable ring state remains behind `&mut`.
unsafe impl Sync for WintunApi {}

/// Dynamically resolved Wintun export table.
struct WintunApi {
    /// Loaded `wintun.dll` module handle.
    module: HMODULE,
    /// Creates or opens an adapter.
    // SAFETY: Function pointer is resolved from wintun.dll and called only
    // with the documented `WintunCreateAdapter` UTF-16/GUID ABI.
    create_adapter: unsafe extern "system" fn(*const u16, *const u16, *const GUID) -> HANDLE,
    /// Closes an adapter handle.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live handle previously returned by WintunCreateAdapter.
    close_adapter: unsafe extern "system" fn(HANDLE),
    /// Starts a packet ring session.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live adapter handle and validated ring-capacity integer.
    start_session: unsafe extern "system" fn(HANDLE, u32) -> HANDLE,
    /// Ends a packet ring session.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle owned by WintunSession.
    end_session: unsafe extern "system" fn(HANDLE),
    /// Returns the read-wait event for a session.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle owned by WintunSession.
    get_read_wait_event: unsafe extern "system" fn(HANDLE) -> HANDLE,
    /// Receives one packet pointer from the ring.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle and valid out-pointer for packet size.
    receive_packet: unsafe extern "system" fn(HANDLE, *mut u32) -> *mut u8,
    /// Releases a received packet back to the ring.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle and pointer previously returned by receive_packet.
    release_receive_packet: unsafe extern "system" fn(HANDLE, *const u8),
    /// Allocates one send packet in the ring.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle and packet length validated against the TUN MTU.
    allocate_send_packet: unsafe extern "system" fn(HANDLE, u32) -> *mut u8,
    /// Commits a send packet to the ring.
    // SAFETY: Function pointer is resolved from wintun.dll and called only with a
    // live session handle and pointer previously returned by allocate_send_packet.
    send_packet: unsafe extern "system" fn(HANDLE, *const u8),
    /// Returns the running Wintun driver version.
    // SAFETY: Function pointer is resolved from wintun.dll and takes no arguments.
    get_running_driver_version: unsafe extern "system" fn() -> u32,
}

impl core::fmt::Debug for WintunApi {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WintunApi")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}

impl Drop for WintunApi {
    fn drop(&mut self) {
        if !self.module.is_null() {
            // SAFETY: `module` is an owned non-null HMODULE loaded with
            // LoadLibraryW and is released exactly once when the API drops.
            let _freed = unsafe { FreeLibrary(self.module) };
            self.module = ptr::null_mut();
        }
    }
}

/// Loads one typed function pointer from a module export.
///
/// # Errors
///
/// Returns [`VpnError::PlatformUnavailable`] when the export is absent or has
/// an unexpected function-pointer representation.
///
/// # Safety
///
/// `module` must be a valid loaded module handle for the lifetime of the call,
/// and `T` must be the exact function-pointer type exported under `name`.
// SAFETY: Caller supplies a valid HMODULE and exact function-pointer type for the named export.
unsafe fn load_symbol<T: Copy>(module: HMODULE, name: &'static [u8]) -> Result<T, VpnError> {
    // SAFETY: caller guarantees `module` is a valid loaded HMODULE and `name`
    // is NUL-terminated.
    let raw = unsafe { GetProcAddress(module, name.as_ptr()) }
        .ok_or(VpnError::PlatformUnavailable("Wintun export missing"))?;
    if size_of::<T>() != size_of_val(&raw) {
        return Err(VpnError::PlatformUnavailable("Wintun export ABI mismatch"));
    }
    // SAFETY: the size check above confirms the function pointer has the same
    // representation as the resolved export and caller supplied its exact type.
    let symbol = unsafe { core::mem::transmute_copy::<_, T>(&raw) };
    Ok(symbol)
}

impl WintunApi {
    /// Loads `wintun.dll` and resolves every required export.
    fn load() -> Result<Self, VpnError> {
        let library: Vec<u16> = "wintun.dll"
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        // SAFETY: `library` is a NUL-terminated UTF-16 string alive for the
        // duration of LoadLibraryW, which does not retain the pointer.
        let module = unsafe { LoadLibraryW(library.as_ptr()) };
        if module.is_null() {
            return Err(VpnError::PlatformUnavailable(
                "wintun.dll unavailable or architecture mismatch",
            ));
        }
        let result = Self::resolve_exports(module);
        if result.is_err() {
            // SAFETY: `module` was just loaded and is not stored on failure.
            let _freed = unsafe { FreeLibrary(module) };
        }
        result
    }

    /// Resolves required exports from a loaded module.
    fn resolve_exports(module: HMODULE) -> Result<Self, VpnError> {
        // SAFETY: all export name literals are NUL-terminated and each target
        // type matches the documented Wintun C prototype.
        let create_adapter = unsafe {
            load_symbol::<unsafe extern "system" fn(*const u16, *const u16, *const GUID) -> HANDLE>(
                module,
                b"WintunCreateAdapter\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let close_adapter = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE)>(module, b"WintunCloseAdapter\0")?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let start_session = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE, u32) -> HANDLE>(
                module,
                b"WintunStartSession\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let end_session = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE)>(module, b"WintunEndSession\0")?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let get_read_wait_event = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE) -> HANDLE>(
                module,
                b"WintunGetReadWaitEvent\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let receive_packet = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE, *mut u32) -> *mut u8>(
                module,
                b"WintunReceivePacket\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let release_receive_packet = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE, *const u8)>(
                module,
                b"WintunReleaseReceivePacket\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let allocate_send_packet = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE, u32) -> *mut u8>(
                module,
                b"WintunAllocateSendPacket\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let send_packet = unsafe {
            load_symbol::<unsafe extern "system" fn(HANDLE, *const u8)>(
                module,
                b"WintunSendPacket\0",
            )?
        };
        // SAFETY: export name is NUL-terminated and prototype matches Wintun.
        let get_running_driver_version = unsafe {
            load_symbol::<unsafe extern "system" fn() -> u32>(
                module,
                b"WintunGetRunningDriverVersion\0",
            )?
        };
        Ok(Self {
            module,
            create_adapter,
            close_adapter,
            start_session,
            end_session,
            get_read_wait_event,
            receive_packet,
            release_receive_packet,
            allocate_send_packet,
            send_packet,
            get_running_driver_version,
        })
    }

    /// Returns the running Wintun driver version.
    fn driver_version(&self) -> u32 {
        // SAFETY: the export is resolved and takes no arguments.
        unsafe { (self.get_running_driver_version)() }
    }
}

/// Maps a Wintun adapter creation failure to a typed VPN error.
fn map_open_error() -> VpnError {
    let code = std::io::Error::last_os_error().raw_os_error();
    if code == Some(5) {
        VpnError::PrivilegeRequired
    } else {
        VpnError::PlatformUnavailable("WintunCreateAdapter failed")
    }
}

/// Owned Wintun adapter plus packet-ring session.
#[derive(Debug)]
pub(super) struct WintunSession {
    /// Loaded API export table.
    api: Arc<WintunApi>,
    /// Adapter handle.
    adapter: HANDLE,
    /// Packet-ring session handle.
    session: HANDLE,
    /// Read-wait event handle owned by Wintun.
    read_event: HANDLE,
}

impl WintunSession {
    /// Opens/creates a Wintun adapter and starts its ring session.
    pub(super) fn open(name: &str, mtu: usize) -> Result<PlatformTun, VpnError> {
        if name.is_empty() || name.encode_utf16().count() > MAX_ADAPTER_NAME_CHARS {
            return Err(VpnError::InvalidConfig("Wintun adapter name out of range"));
        }
        let api = Arc::new(WintunApi::load()?);
        let adapter_name: Vec<u16> = name.encode_utf16().chain(core::iter::once(0)).collect();
        let tunnel_type: Vec<u16> = "Quantlinks"
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        // SAFETY: both UTF-16 buffers are NUL-terminated and alive for the call;
        // a null requested GUID lets Wintun generate one.
        let adapter = unsafe {
            (api.create_adapter)(adapter_name.as_ptr(), tunnel_type.as_ptr(), ptr::null())
        };
        if adapter.is_null() {
            return Err(map_open_error());
        }
        // SAFETY: `adapter` is a live adapter handle just returned by Wintun.
        let session = unsafe { (api.start_session)(adapter, RING_CAPACITY_BYTES) };
        if session.is_null() {
            // SAFETY: `adapter` is owned and not shared; release after failed session start.
            unsafe { (api.close_adapter)(adapter) };
            return Err(VpnError::PlatformUnavailable("WintunStartSession failed"));
        }
        // SAFETY: `session` is a live Wintun session handle.
        let read_event = unsafe { (api.get_read_wait_event)(session) };
        if read_event.is_null() {
            // SAFETY: `session` is owned and live; end it before releasing adapter.
            unsafe { (api.end_session)(session) };
            // SAFETY: `adapter` is owned and live; close after session teardown.
            unsafe { (api.close_adapter)(adapter) };
            return Err(VpnError::PlatformUnavailable(
                "WintunGetReadWaitEvent failed",
            ));
        }
        let _driver_version = api.driver_version();
        Ok(PlatformTun {
            name: String::from(name),
            mtu,
            platform: TunPlatform::WindowsWintun,
            wintun: Some(Self {
                api,
                adapter,
                session,
                read_event,
            }),
        })
    }

    /// Tears down the session and adapter handles once.
    fn close(&mut self) {
        if !self.session.is_null() {
            // SAFETY: `session` is a live session handle owned by this struct.
            unsafe { (self.api.end_session)(self.session) };
            self.session = ptr::null_mut();
        }
        if !self.adapter.is_null() {
            // SAFETY: `adapter` is a live adapter handle owned by this struct.
            unsafe { (self.api.close_adapter)(self.adapter) };
            self.adapter = ptr::null_mut();
        }
    }

    /// Reads one IP packet from the Wintun ring.
    fn read_packet(&mut self, buffer: &mut [u8]) -> Result<usize, VpnError> {
        if self.session.is_null() {
            return Err(VpnError::PlatformUnavailable("Wintun session closed"));
        }
        loop {
            let mut packet_size = 0_u32;
            // SAFETY: `session` is live and `packet_size` is a valid out-pointer.
            let packet = unsafe { (self.api.receive_packet)(self.session, &raw mut packet_size) };
            if !packet.is_null() {
                let length = usize::try_from(packet_size)
                    .map_err(|_| VpnError::PlatformUnavailable("Wintun packet length overflow"))?;
                if length > buffer.len() {
                    // SAFETY: `packet` was returned by Wintun and is released once.
                    unsafe { (self.api.release_receive_packet)(self.session, packet) };
                    return Err(VpnError::FrameTooLarge);
                }
                // SAFETY: Wintun guarantees `packet` points to `length` readable
                // bytes in the ring until released, and `buffer` is writable.
                unsafe { ptr::copy_nonoverlapping(packet, buffer.as_mut_ptr(), length) };
                // SAFETY: `packet` was returned by Wintun and is released once.
                unsafe { (self.api.release_receive_packet)(self.session, packet) };
                return Ok(length);
            }
            // SAFETY: `read_event` is a live event handle owned by the session.
            let wait = unsafe { WaitForSingleObject(self.read_event, INFINITE) };
            if wait == WAIT_OBJECT_0 {
                continue;
            }
            if wait == WAIT_FAILED {
                return Err(VpnError::PlatformUnavailable("Wintun read wait failed"));
            }
            return Err(VpnError::PlatformUnavailable("Wintun read wait aborted"));
        }
    }

    /// Writes one IP packet into the Wintun send ring.
    fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError> {
        if self.session.is_null() {
            return Err(VpnError::PlatformUnavailable("Wintun session closed"));
        }
        if packet.len() > 65_535 {
            return Err(VpnError::FrameTooLarge);
        }
        let length = u32::try_from(packet.len())
            .map_err(|_| VpnError::PlatformUnavailable("Wintun packet length overflow"))?;
        // SAFETY: `session` is live and `length` is the validated packet size.
        let target = unsafe { (self.api.allocate_send_packet)(self.session, length) };
        if target.is_null() {
            return Err(VpnError::PlatformUnavailable("Wintun send ring full"));
        }
        // SAFETY: Wintun guarantees `target` points to `packet.len()` writable
        // bytes until WintunSendPacket is called.
        unsafe { ptr::copy_nonoverlapping(packet.as_ptr(), target, packet.len()) };
        // SAFETY: `target` was allocated by Wintun for this packet and is
        // passed back exactly once.
        unsafe { (self.api.send_packet)(self.session, target) };
        Ok(packet.len())
    }
}

impl Drop for WintunSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Opens a Windows Wintun TUN device.
pub(super) fn open(name: &str, mtu: usize) -> Result<PlatformTun, VpnError> {
    WintunSession::open(name, mtu)
}

/// Returns the running Wintun driver version for diagnostics.
///
/// # Errors
///
/// Returns [`VpnError::PlatformUnavailable`] when `wintun.dll` cannot be loaded.
pub fn wintun_driver_version() -> Result<u32, VpnError> {
    Ok(WintunApi::load()?.driver_version())
}

/// Reads one packet from a platform TUN wrapper holding a Wintun session.
pub(super) fn read_packet(tun: &mut PlatformTun, buffer: &mut [u8]) -> Result<usize, VpnError> {
    tun.wintun
        .as_mut()
        .ok_or(VpnError::PlatformUnavailable("Wintun adapter closed"))?
        .read_packet(buffer)
}

/// Writes one packet to a platform TUN wrapper holding a Wintun session.
pub(super) fn write_packet(tun: &mut PlatformTun, packet: &[u8]) -> Result<usize, VpnError> {
    if packet.len() > tun.mtu {
        return Err(VpnError::FrameTooLarge);
    }
    tun.wintun
        .as_mut()
        .ok_or(VpnError::PlatformUnavailable("Wintun adapter closed"))?
        .write_packet(packet)
}

/// Closes a platform TUN wrapper holding a Wintun session.
pub(super) fn close(tun: &mut PlatformTun) {
    if let Some(mut session) = tun.wintun.take() {
        session.close();
    }
}
