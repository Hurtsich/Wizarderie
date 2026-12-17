//! The lead's watch (plan §11.3): `wzdr wait`, `wzdr inbox` and the stop hook.

use std::io::Read as _;
use std::time::Duration;

use clap::{Args, Subcommand, ValueEnum};
use serde_json::{Value, json};
use wzdr_core::lead::reminders;
use wzdr_core::model::Request;

use super::{Context, field};
use crate::client::{CliError, Client};
use crate::serve;

/// What the server holds a `wait` that names no time (plan §5), and its ceiling.
const WAIT_SECS: u64 = 1_800;
const MAX_WAIT_SECS: u64 = 3_600;
/// The hook runs while the lead is stopping: it gives up rather than holding it.
const HOOK_PATIENCE: Duration = Duration::from_secs(10);
const START_WATCH: &str = "Start the watch: run `wzdr wait` in the background.";

#[derive(Args)]
pub struct WaitArgs {
    /// Give up after this many seconds (default: 1800, at most 3600)
    #[arg(long, value_name = "SECONDS")]
    timeout: Option<u64>,
}

#[derive(Args)]
pub struct InboxArgs {
    /// Mark what is printed as told
    #[arg(long)]
    ack: bool,
}

#[derive(Subcommand)]
pub enum LeadCommand {
    /// The hooks of the lead's harness
    #[command(subcommand)]
    Hook(HookCommand),
}

#[derive(Subcommand)]
pub enum HookCommand {
    /// Run when the lead is about to end its turn: reads the hook's JSON on standard input
    Stop {
        /// The dialect of the harness that calls it
        #[arg(long, value_enum, default_value_t = StopFormat::Claude)]
        format: StopFormat,
    },
    /// Run at the start of each turn of the lead: hands over what the board has to say
    Turn {
        /// The dialect of the harness that calls it
        #[arg(long, value_enum)]
        format: TurnFormat,
    },
}

/// The harnesses whose `Stop` hook the lead's command serves.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StopFormat {
    // Claude Code: `{"decision":"block","reason":…}`, or nothing
    Claude,
    // Antigravity: `{"decision":"continue","reason":…}`, or `{}`
    Agy,
}

/// The harnesses whose per-turn hook the lead's command serves.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TurnFormat {
    // Hermes: `{"context":…}`, or nothing
    Hermes,
}

fn ack(client: &Client, inbox: &Value) -> Result<(), CliError> {
    client.send("POST", "/api/lead/inbox/ack", &json!({"cursor": inbox["cursor"]}))?;
    Ok(())
}

/// The digest, and after it a line for each answer still to apply: they ride on a digest and never
/// wake the lead by themselves (plan §9.3).
fn told(inbox: &Value) -> String {
    let unapplied: Vec<Request> =
        serde_json::from_value(inbox["unapplied"].clone()).unwrap_or_default();
    let mut text = field(inbox, "digest");
    for line in reminders(&unapplied) {
        text.push('\n');
        text.push_str(&line);
    }
    text
}

fn pending(inbox: &Value) -> bool {
    inbox["notices"].as_array().is_some_and(|notices| !notices.is_empty())
}

pub fn wait(context: &Context, args: &WaitArgs) -> Result<(), CliError> {
    let client = context.client()?;
    let secs = args.timeout.unwrap_or(WAIT_SECS).min(MAX_WAIT_SECS);
    let path = format!("/api/lead/wait?timeout={secs}");
    let body = client.get_until_raw(&path, secs)?.ok_or(CliError::Timeout)?;
    // Printed before it is acknowledged: what could not be said is told again.
    context.out.body(&body, &told)?;
    let inbox = serde_json::from_str(&body)
        .map_err(|e| CliError::Unreachable(format!("the server's answer is not JSON: {e}")))?;
    ack(&client, &inbox)
}

pub fn inbox(context: &Context, args: &InboxArgs) -> Result<(), CliError> {
    let client = context.client()?;
    let body = client.get_raw("/api/lead/inbox")?;
    context.out.body(&body, &|inbox| match pending(inbox) {
        true => told(inbox),
        false => "Nothing is waiting for you.".to_owned(),
    })?;
    if args.ack {
        ack(&client, &client.get("/api/lead/inbox")?)?;
    }
    Ok(())
}

/// A hook never fails: whatever goes wrong, the session goes on and the dialect says « nothing » —
/// no output, except `{}` for `agy`.
pub fn run(context: &Context, command: LeadCommand) {
    let LeadCommand::Hook(hook) = command;
    let printed = match hook {
        HookCommand::Stop { format } => {
            let field = match format {
                StopFormat::Claude => "session_id",
                StopFormat::Agy => "conversationId",
            };
            stop_output(format, hook_said(context, field, true).as_deref())
        }
        HookCommand::Turn { format: TurnFormat::Hermes } => {
            turn_output(TurnFormat::Hermes, hook_said(context, "session_id", false).as_deref())
        }
    };
    if let Some(line) = printed {
        context.out.line(&line);
    }
}

/// What the stop hook of `format` prints for `said`, the reason computed below: a pure function.
pub fn stop_output(format: StopFormat, said: Option<&str>) -> Option<String> {
    match (format, said) {
        (StopFormat::Claude, Some(reason)) => {
            Some(json!({"decision": "block", "reason": reason}).to_string())
        }
        (StopFormat::Claude, None) => None,
        (StopFormat::Agy, Some(reason)) => {
            Some(json!({"decision": "continue", "reason": reason}).to_string())
        }
        (StopFormat::Agy, None) => Some("{}".to_owned()),
    }
}

/// What the per-turn hook of `format` prints for the digest `said`: a pure function.
pub fn turn_output(format: TurnFormat, said: Option<&str>) -> Option<String> {
    match (format, said) {
        (TurnFormat::Hermes, Some(digest)) => Some(json!({"context": digest}).to_string()),
        (TurnFormat::Hermes, None) => None,
    }
}

/// What the board has to say to the lead's session, if anything: the digest of what it was not told,
/// and — for a hook that can refuse to stop (`arm`) — the order to arm the watch. The session named
/// in the hook's payload under `session_field` is reported, which lets the application resume it.
fn hook_said(context: &Context, session_field: &str, arm: bool) -> Option<String> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok()?;
    let input: Value = serde_json::from_str(&input).ok()?;
    let client = context.client().ok()?;
    let call = |path: &str, body: Option<&Value>| client.within(path, body, HOOK_PATIENCE).ok();

    if let Some(session) = input[session_field].as_str() {
        let harness = serve::read_config().ok().map(|config| config.lead.harness)?;
        // What lets the application resume the session; its loss holds nothing back.
        call("/api/lead/session", Some(&json!({"harness": harness, "session": session})));
    }
    // The harness is already going on because of this hook: saying it again would loop.
    if input["stop_hook_active"] == true {
        return None;
    }
    let inbox = call("/api/lead/inbox", None)?;
    if pending(&inbox) {
        call("/api/lead/inbox/ack", Some(&json!({"cursor": inbox["cursor"]})))?;
        // The digest a returning lead gets is this one: it ends with the reminders like the others.
        return Some(told(&inbox));
    }
    if !arm {
        return None;
    }
    let status = call("/api/dispatcher", None)?;
    (status["lead"]["armed"] == false).then(|| START_WATCH.to_owned())
}
