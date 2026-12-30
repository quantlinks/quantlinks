// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Overlapped named pipes with independent directions, timeouts, shutdown,
//! and peer process identification.

#![allow(
    unsafe_code,
    reason = "named pipe ACLs, peer process ids, and overlapped I/O need Win32 calls"
)]
#![allow(
    clippy::multiple_unsafe_ops_per_block,
    clippy::significant_drop_tightening,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "the crate boundary confines small, individually commented Win32 calls"
)]

use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::time::Duration;
use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
extern crate alloc;
use alloc::sync::Arc;
use std::sync::{Mutex, MutexGuard};

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};
use windows_sys::core::BOOL;

/// DACL on every pipe: SYSTEM and the pipe's owner only, not inherited.
pub const PIPE_DACL: &str = "D:P(A;;FA;;;SY)(A;;FA;;;OW)";
const BUFFER: u32 = 64 * 1024;
const CHUNK: usize = 64 * 1024;

fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn is(error: &io::Error, code: u32) -> bool {
    error
        .raw_os_error()
        .is_some_and(|seen| seen.cast_unsigned() == code)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn path(name: &str) -> io::Result<Vec<u16>> {
    if name.is_empty()
        || name.len() > 200
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid pipe name",
        ));
    }
    Ok(wide(&format!(r"\\.\pipe\{name}")))
}

fn own(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` was just created for this caller and is owned once.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: null attributes and name request an unnamed manual-reset event.
    own(unsafe { CreateEventW(null(), 1, 0, null()) })
}

fn signal(event: &OwnedHandle) {
    // SAFETY: the event handle is live for this call.
    let _signalled = unsafe { SetEvent(event.as_raw_handle()) };
}

fn millis(timeout: Option<Duration>) -> u32 {
    timeout.map_or(INFINITE, |limit| {
        u32::try_from(limit.as_millis())
            .unwrap_or(INFINITE)
            .clamp(1, INFINITE - 1)
    })
}

/// Memory the system allocated with `LocalAlloc`.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a Win32 call documenting LocalFree.
        let _freed = unsafe { LocalFree(self.0) };
    }
}

/// One direction of a pipe, with its own completion event.
struct Direction(Mutex<OwnedHandle>);

impl Direction {
    fn new() -> io::Result<Self> {
        Ok(Self(Mutex::new(event()?)))
    }

    fn lock(&self) -> MutexGuard<'_, OwnedHandle> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Runs one overlapped operation to completion. The operation has always
    /// finished or been cancelled when this returns.
    fn run(
        &self,
        pipe: HANDLE,
        stop: &OwnedHandle,
        timeout: u32,
        start: impl FnOnce(*mut OVERLAPPED) -> BOOL,
    ) -> io::Result<u32> {
        let done = self.lock();
        // SAFETY: the event handle is live and exclusively used here.
        check(unsafe { ResetEvent(done.as_raw_handle()) })?;
        let mut overlapped = OVERLAPPED {
            hEvent: done.as_raw_handle(),
            ..OVERLAPPED::default()
        };
        let slot: *mut OVERLAPPED = &raw mut overlapped;
        if let Err(error) = check(start(slot)) {
            if !is(&error, ERROR_IO_PENDING) {
                return Err(error);
            }
            let handles = [stop.as_raw_handle(), done.as_raw_handle()];
            // SAFETY: both handles are live and the count matches the array.
            let woke = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) };
            if woke != WAIT_OBJECT_0 + 1 {
                // SAFETY: `slot` identifies the operation this call started.
                let _cancelled = unsafe { CancelIoEx(pipe, slot) };
                let mut moved = 0;
                // SAFETY: waiting here ends the kernel's use of `slot`.
                let finished = unsafe { GetOverlappedResult(pipe, slot, &raw mut moved, 1) };
                // Bytes that raced the cancellation are still delivered.
                if finished != 0 {
                    return Ok(moved);
                }
                return Err(match woke {
                    WAIT_TIMEOUT => io::ErrorKind::TimedOut,
                    WAIT_OBJECT_0 => io::ErrorKind::ConnectionAborted,
                    _ => io::ErrorKind::Other,
                }
                .into());
            }
        }
        let mut moved = 0;
        // SAFETY: `slot` stays valid until completion has been observed.
        check(unsafe { GetOverlappedResult(pipe, slot, &raw mut moved, 1) })?;
        Ok(moved)
    }
}

fn dacl(pipe: HANDLE) -> io::Result<String> {
    let mut descriptor = Local(null_mut());
    // SAFETY: `pipe` is live and only the whole descriptor is requested.
    let status = unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &raw mut descriptor.0,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status.cast_signed()));
    }
    let mut text: *mut u16 = null_mut();
    // SAFETY: `descriptor` holds the descriptor returned above.
    check(unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor.0,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &raw mut text,
            null_mut(),
        )
    })?;
    let _text = Local(text.cast());
    let mut length = 0;
    // SAFETY: the system returned a NUL-terminated string.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` units before the terminator were just inspected.
    Ok(String::from_utf16_lossy(unsafe {
        core::slice::from_raw_parts(text, length)
    }))
}

/// One end of a named pipe that supports simultaneous reading and writing.
pub struct WindowsPipeStream {
    pipe: Mutex<Option<Arc<OwnedHandle>>>,
    stop: OwnedHandle,
    stopped: AtomicBool,
    reader: Direction,
    writer: Direction,
    read_timeout: AtomicU32,
    write_timeout: AtomicU32,
    peer: u32,
}

impl core::fmt::Debug for WindowsPipeStream {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("WindowsPipeStream")
    }
}

impl WindowsPipeStream {
    fn new(pipe: OwnedHandle, server: bool) -> io::Result<Self> {
        let mut peer = 0;
        // SAFETY: `pipe` is a live pipe handle and `peer` receives the id.
        check(unsafe {
            if server {
                GetNamedPipeClientProcessId(pipe.as_raw_handle(), &raw mut peer)
            } else {
                GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut peer)
            }
        })?;
        Ok(Self {
            pipe: Mutex::new(Some(Arc::new(pipe))),
            stop: event()?,
            stopped: AtomicBool::new(false),
            reader: Direction::new()?,
            writer: Direction::new()?,
            read_timeout: AtomicU32::new(INFINITE),
            write_timeout: AtomicU32::new(INFINITE),
            peer,
        })
    }

    /// Connects to a named pipe. The server may identify this client but
    /// may not impersonate it.
    pub fn connect(name: &str) -> io::Result<Self> {
        let path = path(name)?;
        for _ in 0..50 {
            // SAFETY: `path` is a NUL-terminated UTF-16 string.
            let opened = own(unsafe {
                CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            });
            match opened {
                Err(error) if is(&error, ERROR_PIPE_BUSY) => {
                    // SAFETY: `path` is a NUL-terminated UTF-16 string.
                    let _free = unsafe { WaitNamedPipeW(path.as_ptr(), 100) };
                }
                other => return Self::new(other?, false),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    fn handle(&self) -> io::Result<Arc<OwnedHandle>> {
        self.pipe
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .ok_or_else(|| io::ErrorKind::NotConnected.into())
    }

    /// Identifier of the process at the other end, as reported by the kernel.
    #[must_use]
    pub const fn peer_process(&self) -> u32 {
        self.peer
    }

    /// The pipe's DACL in SDDL form.
    pub fn dacl(&self) -> io::Result<String> {
        dacl(self.handle()?.as_raw_handle())
    }

    /// The pipe's owner in SDDL form, such as `O:SY`.
    pub fn owner(&self) -> io::Result<String> {
        use windows_sys::Win32::Security::OWNER_SECURITY_INFORMATION;
        let pipe = self.handle()?;
        let mut descriptor = Local(null_mut());
        // SAFETY: the pipe handle is live and only the descriptor is requested.
        let status = unsafe {
            GetSecurityInfo(
                pipe.as_raw_handle(),
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &raw mut descriptor.0,
            )
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status.cast_signed()));
        }
        let mut text: *mut u16 = null_mut();
        // SAFETY: `descriptor` holds the descriptor returned above.
        check(unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.0,
                SDDL_REVISION_1,
                OWNER_SECURITY_INFORMATION,
                &raw mut text,
                null_mut(),
            )
        })?;
        let _text = Local(text.cast());
        let mut length = 0;
        // SAFETY: the system returned a NUL-terminated string.
        while unsafe { *text.add(length) } != 0 {
            length += 1;
        }
        // SAFETY: `length` units before the terminator were just inspected.
        Ok(String::from_utf16_lossy(unsafe {
            core::slice::from_raw_parts(text, length)
        }))
    }

    /// Sets how long one read or write may wait.
    pub fn set_timeouts(&self, read: Option<Duration>, write: Option<Duration>) {
        self.read_timeout.store(millis(read), Ordering::Relaxed);
        self.write_timeout.store(millis(write), Ordering::Relaxed);
    }

    /// Unblocks both directions and closes this end. Bytes already written
    /// stay readable by the peer.
    pub fn shutdown(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        signal(&self.stop);
        drop(
            self.pipe
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take(),
        );
    }

    fn receive(&self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.stopped.load(Ordering::SeqCst) {
            return Ok(0);
        }
        let Ok(pipe) = self.handle() else {
            return Ok(0);
        };
        let raw = pipe.as_raw_handle();
        let length = buffer.len().min(CHUNK) as u32;
        let target = buffer.as_mut_ptr();
        let timeout = self.read_timeout.load(Ordering::Relaxed);
        let outcome = self.reader.run(raw, &self.stop, timeout, |slot| {
            // SAFETY: `run` completes or cancels before `buffer` is released.
            unsafe { ReadFile(raw, target, length, null_mut(), slot) }
        });
        match outcome {
            Ok(moved) => Ok(moved as usize),
            Err(error)
                if is(&error, ERROR_BROKEN_PIPE)
                    || is(&error, ERROR_NO_DATA)
                    || error.kind() == io::ErrorKind::ConnectionAborted =>
            {
                Ok(0)
            }
            Err(error) => Err(error),
        }
    }

    fn transmit(&self, buffer: &[u8]) -> io::Result<usize> {
        let pipe = self.handle()?;
        if buffer.is_empty() {
            return Ok(0);
        }
        let raw = pipe.as_raw_handle();
        let length = buffer.len().min(CHUNK) as u32;
        let source = buffer.as_ptr();
        let timeout = self.write_timeout.load(Ordering::Relaxed);
        let moved = self.writer.run(raw, &self.stop, timeout, |slot| {
            // SAFETY: `run` completes or cancels before `buffer` is released.
            unsafe { WriteFile(raw, source, length, null_mut(), slot) }
        })?;
        Ok(moved as usize)
    }
}

impl io::Read for &WindowsPipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.receive(buffer)
    }
}
impl io::Write for &WindowsPipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.transmit(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl io::Read for WindowsPipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.receive(buffer)
    }
}
impl io::Write for WindowsPipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.transmit(buffer)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn instance(path: &[u16], dacl: &str, first: bool, most: u32) -> io::Result<OwnedHandle> {
    let text = wide(dacl);
    let mut descriptor = Local(null_mut());
    // SAFETY: `text` is NUL-terminated and the output is freed by `Local`.
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor.0,
            null_mut(),
        )
    })?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let exclusive = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    // SAFETY: every pointer passed here outlives the call.
    own(unsafe {
        CreateNamedPipeW(
            path.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | exclusive,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            most,
            BUFFER,
            BUFFER,
            0,
            &raw const attributes,
        )
    })
}

/// Listener for a pipe only SYSTEM and its owner may open.
pub struct WindowsPipeListener {
    name: String,
    path: Vec<u16>,
    acl: String,
    single: bool,
    waiting: Mutex<Option<OwnedHandle>>,
    accept: Direction,
    stop: OwnedHandle,
}

impl core::fmt::Debug for WindowsPipeListener {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("WindowsPipeListener")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl WindowsPipeListener {
    /// Binds a pipe that accepts any number of clients. Fails when the name
    /// already exists.
    pub fn bind(name: &str) -> io::Result<Self> {
        Self::create(name, PIPE_DACL, false)
    }

    /// Binds a pipe whose access list is the given SDDL descriptor. The
    /// caller is responsible for building it from validated identifiers.
    pub fn bind_with_dacl(name: &str, dacl: &str) -> io::Result<Self> {
        Self::create(name, dacl, false)
    }

    /// Binds a pipe that accepts exactly one client.
    pub fn bind_once(name: &str) -> io::Result<Self> {
        Self::create(name, PIPE_DACL, true)
    }

    fn create(name: &str, acl: &str, single: bool) -> io::Result<Self> {
        let path = path(name)?;
        let most = if single { 1 } else { PIPE_UNLIMITED_INSTANCES };
        Ok(Self {
            waiting: Mutex::new(Some(instance(&path, acl, true, most)?)),
            name: name.to_owned(),
            path,
            acl: acl.to_owned(),
            single,
            accept: Direction::new()?,
            stop: event()?,
        })
    }

    /// Returns the bound pipe name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The DACL of the waiting pipe in SDDL form.
    pub fn dacl(&self) -> io::Result<String> {
        let waiting = self.lock();
        let pipe = waiting.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        dacl(pipe.as_raw_handle())
    }

    fn lock(&self) -> MutexGuard<'_, Option<OwnedHandle>> {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Accepts one client.
    pub fn accept(&self) -> io::Result<WindowsPipeStream> {
        self.accept_within(None)
    }

    /// Accepts one client within `timeout`. A single-use listener is spent
    /// by this call whatever the outcome.
    pub fn accept_within(&self, timeout: Option<Duration>) -> io::Result<WindowsPipeStream> {
        loop {
            let pipe = self.lock().take().ok_or(io::ErrorKind::NotConnected)?;
            let raw = pipe.as_raw_handle();
            let connected = match self.accept.run(raw, &self.stop, millis(timeout), |slot| {
                // SAFETY: `run` completes or cancels before `slot` goes away.
                unsafe { ConnectNamedPipe(raw, slot) }
            }) {
                Err(error) if is(&error, ERROR_PIPE_CONNECTED) => Ok(()),
                other => other.map(drop),
            };
            if !self.single {
                // Keep the name held while this instance changes hands.
                *self.lock() = Some(instance(
                    &self.path,
                    &self.acl,
                    false,
                    PIPE_UNLIMITED_INSTANCES,
                )?);
            }
            match connected.and_then(|()| WindowsPipeStream::new(pipe, true)) {
                Err(error)
                    if !self.single
                        && (is(&error, ERROR_NO_DATA) || is(&error, ERROR_BROKEN_PIPE)) => {}
                other => return other,
            }
        }
    }

    /// Makes a pending and any later accept fail or return.
    pub fn close(&self) {
        signal(&self.stop);
    }
}

/// Derives a stable, user-local pipe name from a control path.
#[must_use]
pub fn control_pipe_name(path: &std::path::Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("quantlinks-access-{hash:016x}")
}

/// Connects to the user-scoped control pipe derived from a state path.
pub fn connect_control(path: &std::path::Path) -> io::Result<WindowsPipeStream> {
    WindowsPipeStream::connect(&control_pipe_name(path))
}
