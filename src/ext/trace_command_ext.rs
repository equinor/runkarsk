use std::{
    collections::HashMap,
    io,
    path::Path,
    process::{Child, Command, ExitStatus, Output},
};

use opentelemetry::propagation::TextMapPropagator as _;
use opentelemetry_sdk::propagation::TraceContextPropagator;

use crate::ext::{LogErrExt, TeeCommandExt};

pub trait TraceCommandExt {
    fn trace(&mut self) -> &mut Self;

    fn trace_spawn(&mut self) -> io::Result<Child>;
    fn trace_output(&mut self) -> io::Result<Output>;
    fn trace_status(&mut self) -> io::Result<ExitStatus>;
    fn trace_tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> io::Result<ExitStatus>;
}

impl TraceCommandExt for Command {
    fn trace(&mut self) -> &mut Self {
        let mut fields = HashMap::new();
        TraceContextPropagator::new().inject(&mut fields);
        self.envs(fields)
    }

    #[tracing::instrument]
    fn trace_spawn(&mut self) -> io::Result<Child> {
        self.trace().spawn().log_err()
    }

    #[tracing::instrument]
    fn trace_output(&mut self) -> io::Result<Output> {
        self.trace().output().log_err()
    }

    #[tracing::instrument]
    fn trace_status(&mut self) -> io::Result<ExitStatus> {
        self.trace().status().log_err()
    }

    #[tracing::instrument(skip(stdout_path, stderr_path))]
    fn trace_tee(
        &mut self,
        stdout_path: impl AsRef<Path>,
        stderr_path: impl AsRef<Path>,
    ) -> io::Result<ExitStatus> {
        self.trace().tee(stdout_path, stderr_path).log_err()
    }
}
