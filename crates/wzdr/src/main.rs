//! `wzdr`: the server and the command line everybody acts through.

mod client;
mod cmd;
mod fake;
mod serve;

use clap::Parser;

#[derive(Parser)]
#[command(name = "wzdr", version, about, long_about = None)]
struct Cli {}

fn main() {
    Cli::parse();
}
