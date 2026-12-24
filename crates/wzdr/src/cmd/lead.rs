//! The lead's watch (plan §11.3): `wzdr wait`, `wzdr inbox` and the stop hook.

use crate::text::{pick, tr};
use std::io::Read as _;
use std::os::unix::process::CommandExt as _;
use std::time::Duration;

use clap::{Args, Subcommand, ValueEnum};
use serde_json::{Value, json};
use wzdr_core::lead::reminders;
use wzdr_core::model::Request;
use wzdr_core::ports::LeadLaunch;

use super::{Context, field};
use crate::client::{CliError, Client, not_json};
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
    /// Run the lead's session in this terminal: the harness the server names, in the project's folder
    Start,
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
    let inbox = serde_json::from_str(&body).map_err(not_json)?;
    ack(&client, &inbox)
}

pub fn inbox(context: &Context, args: &InboxArgs) -> Result<(), CliError> {
    let client = context.client()?;
    let body = client.get_raw("/api/lead/inbox")?;
    context.out.body(&body, &|inbox| match pending(inbox) {
        true => told(inbox),
        false => pick("Nothing is waiting for you.", "Rien ne vous attend.").to_owned(),
    })?;
    if args.ack {
        ack(&client, &client.get("/api/lead/inbox")?)?;
    }
    Ok(())
}

/// The lead's session as the desktop shell runs it: the launch specification the server holds,
/// applied here — the project's folder, the launch's environment, then the harness itself, or the
/// installation's assistant while the installation is not complete. The environment is set, never
/// printed: it holds the lead's token.
pub fn start(context: &Context) -> Result<(), CliError> {
    let client = context.client()?;
    let spec: LeadLaunch =
        serde_json::from_value(client.get("/api/lead/spec")?).map_err(not_json)?;
    std::env::set_current_dir(&spec.cwd).map_err(|e| {
        CliError::refused(tr!(
            "cannot stand in the project's folder: {e}",
            "impossible de se placer dans le dossier du projet : {e}"
        ))
    })?;
    let mut command = session_command(&spec);
    // Replaces this process: what the harness says, the terminal that ran the command sees.
    let failure = command.exec();
    Err(CliError::refused(tr!(
        "cannot run the session the server named: {failure}",
        "impossible de lancer la session que le serveur a nommée : {failure}"
    )))
}

/// The process the specification describes, with this process's environment under the launch's own.
/// The launch's token is the only one: a token of the caller's own shell never reaches the session,
/// which matters for the assistant, whose launch carries none. Nothing goes on the argument list,
/// where `ps` would show it. The lead is an agent: its command line stays English.
fn session_command(spec: &LeadLaunch) -> std::process::Command {
    let mut command = std::process::Command::new(&spec.program);
    command
        .args(&spec.args)
        .env_remove("WZDR_TOKEN")
        .env_remove("WZDR_LANG")
        .envs(spec.env.iter().map(|(name, value)| (name.as_str(), value.as_str())));
    command
}

/// A hook never fails: whatever goes wrong, the session goes on and the dialect says « nothing » —
/// no output, except `{}` for `agy`.
pub fn run(context: &Context, command: LeadCommand) -> Result<(), CliError> {
    match command {
        LeadCommand::Start => start(context),
        LeadCommand::Hook(hook) => {
            let printed = match hook {
                HookCommand::Stop { format } => {
                    let field = match format {
                        StopFormat::Claude => "session_id",
                        StopFormat::Agy => "conversationId",
                    };
                    stop_output(format, stop_hook(context, field, true).as_deref())
                }
                HookCommand::Turn { format: TurnFormat::Hermes } => turn_output(
                    TurnFormat::Hermes,
                    stop_hook(context, "session_id", false).as_deref(),
                ),
            };
            if let Some(line) = printed {
                context.out.line(&line);
            }
            Ok(())
        }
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
fn stop_hook(context: &Context, session_field: &str, arm: bool) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::{LeadLaunch, session_command};

    fn set_by(spec: &LeadLaunch, name: &str) -> Option<Option<String>> {
        session_command(spec)
            .get_envs()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
    }

    #[test]
    fn the_assistant_gets_no_token_of_the_caller_s_shell() {
        let assistant = LeadLaunch {
            program: "wzdr".into(),
            args: vec!["setup".into()],
            env: vec![("WZDR_URL".into(), "http://127.0.0.1:1".into())],
            cwd: "/".into(),
            resumed: false,
            assistant: true,
        };
        // `Some(None)` is a variable the child does not get.
        assert_eq!(set_by(&assistant, "WZDR_TOKEN"), Some(None));
        assert_eq!(set_by(&assistant, "WZDR_LANG"), Some(None));
        assert_eq!(set_by(&assistant, "WZDR_URL"), Some(Some("http://127.0.0.1:1".into())));
    }
}
