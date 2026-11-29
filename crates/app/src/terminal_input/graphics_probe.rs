//! Let the image library query the terminal without consuming the reader's input.
use nix::unistd::read;
use ratatui_image::picker::{Picker, cap_parser::QueryStdioOptions};
use std::{
    fs::File,
    io::{self, IsTerminal, Write},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    thread::{self, JoinHandle},
};

pub(super) struct Query {
    master: File,
    worker: JoinHandle<Option<Picker>>,
    complete: bool,
}

impl Query {
    pub fn start() -> Option<Self> {
        if !io::stdout().is_terminal() {
            return None;
        }
        let (master, slave) = private_pty().ok()?;
        let options = QueryStdioOptions {
            stdio: Some((slave.try_clone().ok()?, slave)),
            ..Default::default()
        };
        let worker = thread::Builder::new()
            .name("terminal-graphics-query".into())
            .spawn(move || Picker::from_query_stdio_with_options(options).ok())
            .ok()?;
        Some(Self {
            master,
            worker,
            complete: false,
        })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.master.as_fd()
    }

    /// The foreground loop owns stdout. This keeps capability queries between frames.
    pub fn forward_query(&self) -> io::Result<()> {
        let mut buf = [0; 4096];
        let size = read(&self.master, &mut buf)?;
        if size == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut out = io::stdout().lock();
        out.write_all(&buf[..size])?;
        out.flush()
    }

    pub fn reply(&mut self, bytes: &[u8], complete: bool) {
        if !self.complete && !bytes.is_empty() && self.master.write_all(bytes).is_ok() {
            self.complete = complete;
        }
    }

    /// The library closes the slave after a reply or timeout. The real TTY
    /// always stays in the ordinary input loop, including during negotiation.
    pub fn finish(self) -> Option<Picker> {
        drop(self.master);
        let picker = self.worker.join().ok()?;
        self.complete.then_some(picker).flatten()
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn private_pty() -> nix::Result<(File, OwnedFd)> {
    use nix::{
        fcntl::{OFlag, open},
        pty::{grantpt, posix_openpt, ptsname_r, unlockpt},
        sys::stat::Mode,
    };
    let flags = OFlag::O_RDWR | OFlag::O_NOCTTY | OFlag::O_CLOEXEC;
    let master = posix_openpt(flags | OFlag::O_NONBLOCK)?;
    grantpt(&master)?;
    unlockpt(&master)?;
    let slave = open(ptsname_r(&master)?.as_str(), flags, Mode::empty())?;
    Ok((File::from(OwnedFd::from(master)), slave))
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn private_pty() -> nix::Result<(File, OwnedFd)> {
    use nix::{
        fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
        pty::openpty,
    };
    let pair = openpty(None, None)?;
    for descriptor in [&pair.master, &pair.slave] {
        fcntl(descriptor, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC))?;
    }
    fcntl(&pair.master, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
    Ok((File::from(pair.master), pair.slave))
}
