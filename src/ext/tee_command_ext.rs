use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    os::fd::AsFd,
    path::Path,
    process::{ChildStderr, ChildStdout, Command, Output, Stdio},
};

use nix::{
    libc::PIPE_BUF,
    sys::epoll::{Epoll, EpollCreateFlags, EpollEvent, EpollFlags},
};

use crate::ext::LogErrExt as _;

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
    data: Vec<u8>,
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
            data: vec![],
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
                self.epoll
                    .delete(self.in_stream.as_fd())
                    .log_err_and_ignore();
            }
            Ok(count) => {
                self.in_stream.write_all(&buffer[..count]).unwrap();
                self.out_file.write_all(&buffer[..count]).unwrap();
                self.data.extend_from_slice(&buffer[..count]);
            }
            Err(_) => {}
        }
    }

    fn closed(&self) -> bool {
        self.closed
    }

    fn close(&mut self) {
        self.epoll
            .delete(self.in_stream.as_fd())
            .log_err_and_ignore();
        self.in_stream.flush().log_err_and_ignore();
        self.out_file.flush().log_err_and_ignore();
        self.closed = true;
    }
}

pub trait TeeCommandExt {
    fn tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> std::io::Result<Output>;
}

impl TeeCommandExt for Command {
    fn tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> std::io::Result<Output> {
        let mut child = self.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let epoll = Epoll::new(EpollCreateFlags::empty()).map_err(nix_error)?;

        let mut streams: HashMap<u64, StreamTee> = HashMap::new();
        let add_stream = |streams: &mut HashMap<_, _>, stream: ChildStream, path: &Path| {
            let _ = streams.insert(stream.id(), StreamTee::register(&epoll, stream, path));
        };

        if let Some(stream) = child.stdout.take() {
            add_stream(
                &mut streams,
                ChildStream::from_stdout(stream),
                stdout_path.as_ref(),
            );
        } else {
            tracing::error!("Child's stdout is not available");
        }
        if let Some(stream) = child.stderr.take() {
            add_stream(
                &mut streams,
                ChildStream::from_stderr(stream),
                stderr_path.as_ref(),
            );
        } else {
            tracing::error!("Child's stderr is not available");
        }

        let mut events = [EpollEvent::empty(); 2];

        while !streams.iter().any(|(_, s)| s.closed()) {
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
                if let Some(s) = streams.get_mut(&event.data()) {
                    s.process();
                }
            }
        }

        let mut stdout_output = vec![];
        let mut stderr_output = vec![];
        for (i, mut s) in streams.drain() {
            s.close();
            if i == 0 {
                stdout_output = s.data;
            } else {
                stderr_output = s.data;
            }
        }
        let status = child.wait()?;

        Ok(Output {
            status,
            stdout: stdout_output,
            stderr: stderr_output,
        })
    }
}

fn nix_error(error: nix::errno::Errno) -> std::io::Error {
    std::io::Error::from_raw_os_error(error as i32)
}
