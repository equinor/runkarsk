use runkarsk::ext::TraceCommandExt;
use runkarsk::telemetry;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

fn main() {
    telemetry::run_main(env!("CARGO_BIN_NAME"), || {
        let args_os: Vec<_> = std::env::args_os().skip(1).collect();

        let mut command = Command::new(&args_os[0]);

        command.args(&args_os[1..]);
        command.trace_status().unwrap().into_raw()
    });
}
