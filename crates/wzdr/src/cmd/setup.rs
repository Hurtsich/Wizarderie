//! `wzdr setup`: the state of the installation (plan I3 §12.1). The conversation that makes it
//! complete is the assistant's, not this file's.

use clap::Args;
use serde_json::Value;

use super::{Context, field};
use crate::client::CliError;

#[derive(Args)]
pub struct SetupArgs {
    /// Print the six steps and exit 1 when the installation is not complete; starts no server
    #[arg(long)]
    status: bool,
}

/// One line a step: a mark, the step, its detail, and what to do when it is not done.
fn step_line(step: &Value) -> String {
    let done = step["done"] == true;
    let mut line = format!(
        "[{}] {} — {}",
        if done { "x" } else { " " },
        field(step, "id"),
        field(step, "detail")
    );
    let fix = field(step, "fix");
    if !done && !fix.is_empty() {
        line.push_str(&format!(" — to do: {fix}"));
    }
    line
}

fn human(state: &Value) -> String {
    let steps: Vec<String> =
        state["steps"].as_array().into_iter().flatten().map(step_line).collect();
    steps.join("\n")
}

/// The state read from the server; exit 1 when it is not complete.
pub fn run(context: &Context, _args: &SetupArgs) -> Result<(), CliError> {
    let body = context.client()?.get_raw("/api/setup")?;
    context.out.body(&body, &human)?;
    let state: Value = serde_json::from_str(&body)
        .map_err(|e| CliError::Unreachable(format!("the server's answer is not JSON: {e}")))?;
    if state["complete"] == true {
        return Ok(());
    }
    Err(CliError::refused("the installation is not complete"))
}
