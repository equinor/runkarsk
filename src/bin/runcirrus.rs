use clap::CommandFactory as _;
use clap::error::ErrorKind;
use runkarsk::common_args::CommonArgs;

use runkarsk::queue_system::QueueSystem;
use runkarsk::spec::Spec;
use runkarsk::{common_args, telemetry};
use std::env;
use tracing::instrument;

#[instrument(skip(args), fields(param.args = %serde_json::to_string(&args).unwrap_or_else(|_| "<failed to serialize>".to_string()), otel.kind = "server"))]
fn start(args: CommonArgs) -> i32 {
    let spec = match Spec::new("cirrus", args.input.unwrap(), args.version) {
        Ok(spec) => spec,
        Err(err) => {
            eprintln!("{err}");
            tracing::error!("{}", err);
            return 1;
        }
    };

    let qs = QueueSystem::from_args(&args.queue_args)
        .map_err(|err| CommonArgs::command().error(ErrorKind::ValueValidation, err))
        .unwrap_or_else(|err| err.exit());

    let mpirun_path = spec.get_bin("mpirun").to_owned();
    let output_directory = args
        .output_directory
        .unwrap_or(spec.get_case_dir().to_owned());
    let mut command = qs.command();

    let input = match spec.get_input() {
        Ok(x) => x,
        Err(e) => {
            tracing::error!(error = ?e, path = ?spec.get_raw_input(), "Could not find input file {:?}", spec.get_raw_input());
            return 1;
        }
    };

    command
        .arg("-C")
        .arg(output_directory)
        .arg("-c")
        .arg(spec.get_case_name())
        .arg("-M")
        .arg(mpirun_path)
        .arg(spec.get_bin("cirrus"))
        .arg("-cirrusin")
        .arg(input);

    qs.exec(command).unwrap();
    0
}

fn main() {
    let code = telemetry::run_main(env!("CARGO_BIN_NAME"), || {
        match common_args::parse(env!("CARGO_BIN_NAME")) {
            Err(code) => code,
            Ok(args) => start(args),
        }
    });

    std::process::exit(code);
}
