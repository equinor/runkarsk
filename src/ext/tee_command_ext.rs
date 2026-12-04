use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsFd,
    path::Path,
    process::{ChildStderr, ChildStdout, Command, ExitStatus, Stdio},
};

use nix::{
    libc::PIPE_BUF,
    sys::epoll::{Epoll, EpollCreateFlags, EpollEvent, EpollFlags},
};

enum ChildStream {
    Stdout(ChildStdout),
    Stderr(ChildStderr),
}

impl ChildStream {
    fn from_stdout(child: ChildStdout) -> Self {
        Self::Stdout(child)
    }

    fn from_stderr(child: ChildStderr) -> Self {
        Self::Stderr(child)
    }

    fn id(&self) -> u64 {
        match self {
            Self::Stdout(_) => 0,
            Self::Stderr(_) => 1,
        }
    }

    fn read(&mut self, data: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Stdout(s) => s.read(data),
            Self::Stderr(s) => s.read(data),
        }
    }

    fn write_all(&self, data: &[u8]) -> std::io::Result<()> {
        match self {
            Self::Stdout(_) => std::io::stdout().write_all(data),
            Self::Stderr(_) => std::io::stderr().write_all(data),
        }
    }

    fn flush(&self) -> std::io::Result<()> {
        match self {
            Self::Stdout(_) => std::io::stdout().flush(),
            Self::Stderr(_) => std::io::stderr().flush(),
        }
    }
}

impl AsFd for ChildStream {
    fn as_fd(&self) -> std::os::unix::prelude::BorrowedFd<'_> {
        match self {
            Self::Stdout(s) => s.as_fd(),
            Self::Stderr(s) => s.as_fd(),
        }
    }
}

struct StreamTee<'a> {
    epoll: &'a Epoll,
    in_stream: ChildStream,
    out_file: File,
    closed: bool,
}

impl<'a> StreamTee<'a> {
    fn register(epoll: &'a Epoll, in_stream: ChildStream, out_file_path: impl AsRef<Path>) -> Self {
        let out_file = File::create(out_file_path).unwrap();
        let _ = epoll.add(
            in_stream.as_fd(),
            EpollEvent::new(EpollFlags::EPOLLIN, in_stream.id()),
        );
        Self {
            epoll,
            in_stream,
            out_file,
            closed: false,
        }
    }

    fn process(&mut self) {
        if self.closed {
            return;
        }

        let mut buffer = [0_u8; PIPE_BUF];

        match self.in_stream.read(&mut buffer) {
            Ok(0) => {
                /* 0 bytes read => EOF */
                self.closed = true;
                let _ = self.epoll.delete(self.in_stream.as_fd());
            }
            Ok(count) => {
                self.in_stream.write_all(&buffer[..count]).unwrap();
                self.out_file.write_all(&buffer[..count]).unwrap();
            }
            Err(_) => {}
        }
    }

    fn closed(&self) -> bool {
        self.closed
    }

    fn close(&mut self) {
        let _ = self.epoll.delete(self.in_stream.as_fd());
        let _ = self.in_stream.flush();
        let _ = self.out_file.flush();
        self.closed = true;
    }
}

pub trait TeeCommandExt {
    fn tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> std::io::Result<ExitStatus>;
}

impl TeeCommandExt for Command {
    fn tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> std::io::Result<ExitStatus> {
        let mut child = self.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();

        let epoll = Epoll::new(EpollCreateFlags::empty()).map_err(nix_error)?;
        let mut stdout_tee =
            StreamTee::register(&epoll, ChildStream::from_stdout(stdout), stdout_path);
        let mut stderr_tee =
            StreamTee::register(&epoll, ChildStream::from_stderr(stderr), stderr_path);

        let mut events = [EpollEvent::empty(); 2];

        while stdout_tee.closed() || stderr_tee.closed() {
            let count = match epoll.wait(&mut events, None::<u16>) {
                Ok(count) => count,
                Err(nix::errno::Errno::EINTR) => continue,
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(nix_error(error));
                }
            };

            for event in &events[..count] {
                match event.data() {
                    0 => {
                        stdout_tee.process();
                    }
                    1 => {
                        stderr_tee.process();
                    }
                    _ => unreachable!(),
                }
            }
        }

        stdout_tee.close();
        stderr_tee.close();
        child.wait()
    }
}

fn nix_error(error: nix::errno::Errno) -> std::io::Error {
    std::io::Error::from_raw_os_error(error as i32)
}
