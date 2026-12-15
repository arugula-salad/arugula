//! The local daemon's named pipe, as a [`Stream`] (Windows).
//!
//! Opened as a plain (synchronous) handle, which is enough for one thread
//! that reads and writes in turn: a read only blocks when asked to, and
//! "non-blocking" reads ask the pipe first how much is waiting
//! (`PeekNamedPipe`), so `attach`'s loop never sits in a read while
//! it has something to write (S29).
//!
//! The pipe's name is known in advance, so another account on the machine
//! could make it while the daemon is down: [`PipeStream::connect`] talks
//! only to a server that runs as this user, as the daemon checks its
//! clients.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    path::Path,
    ptr,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_BROKEN_PIPE, HANDLE},
    Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    System::{
        Pipes::{GetNamedPipeServerProcessId, PeekNamedPipe},
        Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

pub struct PipeStream {
    file: File,
    nonblocking: AtomicBool,
    timeout: Mutex<Option<Duration>>,
}

/// Every instance of the pipe is serving someone: the next is a moment away.
const ERROR_PIPE_BUSY: i32 = 231;

impl PipeStream {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(path) {
                Ok(file) => {
                    if !served_by_me(file.as_raw_handle() as HANDLE)? {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            format!("{} is served by another user's process, not your arugulad", path.display()),
                        ));
                    }
                    return Ok(Self { file, nonblocking: AtomicBool::new(false), timeout: Mutex::new(None) });
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Bytes waiting; `None` once the other end has gone.
    fn waiting(&self) -> Option<u32> {
        let mut avail = 0u32;
        // SAFETY: peeking our own pipe handle, no buffer.
        let ok = unsafe {
            PeekNamedPipe(self.file.as_raw_handle(), ptr::null_mut(), 0, ptr::null_mut(), &mut avail, ptr::null_mut())
        };
        (ok != 0).then_some(avail)
    }

    pub fn readable(&self) -> bool {
        // Gone counts: the read that follows says so.
        self.waiting().is_none_or(|n| n > 0)
    }

    pub fn set_nonblocking(&self, on: bool) {
        self.nonblocking.store(on, Ordering::Relaxed);
    }

    pub fn set_timeout(&self, t: Option<Duration>) {
        *self.timeout.lock().unwrap() = t;
    }
}

/// The process serving `pipe` runs as this process's user.
fn served_by_me(pipe: HANDLE) -> io::Result<bool> {
    // SAFETY: Win32 calls on a handle we hold and one we open and close here.
    unsafe {
        let mut pid = 0u32;
        if GetNamedPipeServerProcessId(pipe, &mut pid) == 0 {
            return Err(io::Error::last_os_error());
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return Err(io::Error::last_os_error());
        }
        let theirs = token_user(p);
        CloseHandle(p);
        let ours = token_user(GetCurrentProcess())?;
        Ok(EqualSid(sid_of(&theirs?), sid_of(&ours)) != 0)
    }
}

/// A process's `TOKEN_USER`, as GetTokenInformation fills it.
fn token_user(process: HANDLE) -> io::Result<Vec<u8>> {
    // SAFETY: Win32 calls with valid buffers; the token is closed here.
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr() as *mut _, len, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(buf)
    }
}

fn sid_of(user: &[u8]) -> *mut std::ffi::c_void {
    // SAFETY: `user` is a TOKEN_USER buffer from GetTokenInformation.
    unsafe { (*(user.as_ptr() as *const TOKEN_USER)).User.Sid }
}

impl Read for PipeStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let nonblocking = self.nonblocking.load(Ordering::Relaxed);
        let timeout = *self.timeout.lock().unwrap();
        if !nonblocking && timeout.is_none() {
            return match self.file.read(buf) {
                Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
                r => r,
            };
        }
        let deadline = timeout.map(|t| Instant::now() + t);
        loop {
            match self.waiting() {
                // The daemon closed its end.
                None => return Ok(0),
                Some(0) if nonblocking => return Err(io::ErrorKind::WouldBlock.into()),
                Some(0) => {
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Some(n) => {
                    let n = (n as usize).min(buf.len());
                    return self.file.read(&mut buf[..n]);
                }
            }
        }
    }
}

impl Write for PipeStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::PIPE_ACCESS_DUPLEX, System::Pipes::CreateNamedPipeW,
    };

    use super::*;

    #[test]
    fn talks_to_a_pipe_this_user_serves() {
        let name = format!(r"\\.\pipe\arugula-cli-test-{}", std::process::id());
        let wide: Vec<u16> = std::ffi::OsStr::new(&name).encode_wide().chain(Some(0)).collect();
        // Byte mode, one instance.
        // SAFETY: a valid name; the handle is closed below.
        let server = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX, 0, 1, 4096, 4096, 0, ptr::null()) };
        assert_ne!(server, INVALID_HANDLE_VALUE);
        let client = PipeStream::connect(Path::new(&name)).expect("our own pipe");
        assert!(served_by_me(client.file.as_raw_handle() as HANDLE).unwrap());
        drop(client);
        // SAFETY: the handle made above.
        unsafe { CloseHandle(server) };
    }
}
