use crate::ext::LogErrExt;
use crate::queue_args::QueueArgs;
use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser};
use serde::Serialize;
use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Parser, Serialize)]
pub struct CommonArgs {
    /// Cirrus .in input file
    #[arg(required_unless_present = "print_versions")]
    pub input: Option<PathBuf>,

    #[command(flatten)]
    pub queue_args: QueueArgs,

    /// Version of Cirrus to use
    #[arg(short = 'v', long)]
    pub version: Option<String>,

    /// Directory to store the output to
    #[arg(short = 'o', long)]
    pub output_directory: Option<PathBuf>,

    /// Exclusive node usage [default: shared]
    #[arg(short = 'e', long)]
    pub exclusive: bool,

    /// Output Cirrus versions and exit
    #[arg(long)]
    pub print_versions: bool,

    /// Print the command that would be executed
    #[arg(long)]
    pub dry_run: bool,

    /// OpenTelemetry Trace ID
    #[arg(long, hide = true)]
    pub otel_trace_id: Option<String>,

    /// OpenTelemetry parent span ID
    #[arg(long, hide = true)]
    pub otel_parent_span_id: Option<String>,
}

fn converted_deprecated_args() -> Vec<OsString> {
    env::args_os()
        .map(|arg| match arg.to_str() {
            Some("-nm") => OsString::from("-n"),
            Some("-nn") => OsString::from("-m"),
            _ => arg,
        })
        .collect()
}

pub fn parse(bin_name: &'static str) -> Result<CommonArgs, i32> {
    CommonArgs::command_for_update()
        .bin_name(bin_name)
        .try_get_matches_from(converted_deprecated_args())
        .and_then(|matches| CommonArgs::from_arg_matches(&matches))
        .map_err(|err| {
            match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {},
                _ => tracing::error!(error_kind = %err.kind(), error = %err, "command-line parse error")
            }

            err.print().log_err_and_ignore();
            err.exit_code()
        })
}
