use runkarsk::ext::TraceCommandExt as _;
use runkarsk::util::have_linux_module;
use runkarsk::{config, telemetry};
use serde::Serialize;
use tracing::instrument;

use std::num::NonZero;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};

use clap::Parser;
use std::process::Command;

#[derive(Parser, Debug, Serialize)]
struct Args {
    #[arg(short = 'C')]
    output_directory: PathBuf,

    #[arg(short = 'c')]
    case: String,

    #[arg(short = 'n')]
    num_tasks: NonZero<usize>,

    #[arg(short = 'M')]
    mpirun_path: PathBuf,

    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 1..)]
    program_args: Vec<String>,
}

fn build_command(args: &Args) -> Command {
    let monitor_path = std::env::current_exe().unwrap().with_file_name("monitor");

    let mut command = Command::new(args.mpirun_path.clone());
    command
        .current_dir(&args.output_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if have_linux_module("bnxt_re") {
        command.args(["-mca", "btl", "vader,self,tcp", "-mca", "pml", "^ucx"]);
    }

    if let Some(machinefile) = config::MACHINEFILES.iter().find_map(std::env::var_os) {
        let text = std::fs::read_to_string(&machinefile);
        tracing::info!(path = ?machinefile, "machinefile: {text:#?}");
        command.arg("-machinefile").arg(machinefile);
    } else {
        command.arg("-np").arg(args.num_tasks.to_string());
    }

    command.arg(monitor_path);
    command.args(&args.program_args);
    command
}

#[instrument(skip(args), fields(param.args = %serde_json::to_string(&args).unwrap_or_else(|_| "<failed to serialize>".to_string()), otel.kind = "server"))]
fn start(args: Args) -> ExitStatus {
    let args = Args::parse();
    let mut command = build_command(&args);

    let _ = std::fs::create_dir_all(&args.output_directory);

    let output = command
        .trace_tee(
            args.output_directory.join(format!("{}.LOG", args.case)),
            args.output_directory.join(format!("{}.ERR", args.case)),
        )
        .expect("Could not start job");

    let status = output.status;
    let stdout = str::from_utf8(output.stdout.as_slice()).unwrap_or_default();
    let stderr = str::from_utf8(output.stderr.as_slice()).unwrap_or_default();
    tracing::info!(status = %status, file = "stdout", stdout);
    tracing::info!(status = %status, file = "stderr", stderr);
    tracing::info!(status = %status, "program exited with {status}");

    status
}

fn main() {
    let status = telemetry::run_main(env!("CARGO_BIN_NAME"), || {
        let args = Args::parse();
        start(args)
    });

    std::process::exit(status.into_raw());
}
