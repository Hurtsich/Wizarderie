//! `wzdr hook` (hidden): what a plug-in of a harness runs, so that the plug-in is a few lines.
//!
//! A hook that fails must cost the session nothing: whatever goes wrong, the exit is 0 and the output
//! is what the format has for « nothing » — `{}` for `agy`, no output for `text`.

use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use serde_json::{Value, json};
use wzdr_harness::steer;

use crate::client::CliError;

#[derive(Subcommand)]
pub enum HookCommand {
    /// Hand the messages of the run's inbox to the session
    Steer {
        /// How the harness reads what a hook prints
        #[arg(long, value_enum)]
        format: Format,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    /// `agy`'s `PreInvocation`: the JSON object that injects a step
    Agy,
    /// The block alone
    Text,
}

pub fn run(command: &HookCommand) -> Result<(), CliError> {
    match command {
        HookCommand::Steer { format } => {
            // A failure is the session's lost message at worst, never its trouble.
            let printed = steer_output(*format, &mut std::io::stdin().lock());
            if let Some(text) = printed {
                println!("{text}");
            }
            Ok(())
        }
    }
}

/// The inbox of the run this hook is called in, from the variable that names it.
fn inbox() -> Option<PathBuf> {
    std::env::var_os(steer::INBOX_VAR).filter(|path| !path.is_empty()).map(PathBuf::from)
}

/// What `hook steer` prints, or nothing.
pub fn steer_output(format: Format, input: &mut dyn std::io::Read) -> Option<String> {
    match format {
        Format::Text => {
            let block = steer::block(&inbox().and_then(|path| steer::drain(&path).ok())?);
            Some(block).filter(|text| !text.is_empty())
        }
        Format::Agy => Some(agy(input).to_string()),
    }
}

/// A sub-agent's call carries its own `conversationId` and the root's `rootConversationId`; it names no
/// parent (measured, `docs/plans/i3/agy.md`). The root's call has the two equal, or no root at all.
fn is_root(payload: &Value) -> bool {
    let id = |key: &str| payload[key].as_str().filter(|text| !text.is_empty());
    match (id("conversationId"), id("rootConversationId")) {
        (Some(conversation), Some(root)) => conversation == root,
        _ => true,
    }
}

fn agy(input: &mut dyn std::io::Read) -> Value {
    let nothing = json!({});
    let mut raw = String::new();
    if input.read_to_string(&mut raw).is_err() {
        return nothing;
    }
    match serde_json::from_str::<Value>(&raw) {
        Ok(payload) if payload.is_object() && is_root(&payload) => {}
        _ => return nothing,
    }
    let Some(messages) = inbox().and_then(|path| steer::drain(&path).ok()) else {
        return nothing;
    };
    if messages.is_empty() {
        return nothing;
    }
    json!({"injectSteps": [{"userMessage": steer::block(&messages)}]})
}
