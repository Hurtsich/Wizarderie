//! `wzdr`: the server and the command line everybody acts through (plan §13.3).

mod client;
mod cmd;
mod fake;
mod serve;

use std::io::Write as _;
use std::process::ExitCode;

use clap::Parser;

use crate::client::{CliError, Out};
use crate::cmd::{Command, Context};

#[derive(Parser)]
#[command(
    name = "wzdr",
    version,
    about = "A board of cards worked by headless agents: the server and its command line",
    long_about = None,
    disable_help_subcommand = true
)]
struct Cli {
    /// Print the API's JSON, one document and nothing else
    #[arg(long, global = true)]
    json: bool,
    /// The server to talk to (default: `WZDR_URL`, else the local one)
    #[arg(long, global = true, value_name = "URL")]
    url: Option<String>,
    #[command(subcommand)]
    command: Command,
}

fn main() -> ExitCode {
    // A usage error exits 2, as clap does.
    let cli = Cli::parse();
    let context = Context { url: cli.url, out: Out { json: cli.json } };
    match cmd::run(&context, cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error, cli.json);
            ExitCode::from(error.exit_code())
        }
    }
}

fn report(error: &CliError, json: bool) {
    let mut stderr = std::io::stderr();
    let _ = if json {
        writeln!(stderr, "{}", error.to_json())
    } else {
        writeln!(stderr, "wzdr: {error}")
    };
}
