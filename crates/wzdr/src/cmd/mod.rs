//! The commands (plan §13.3), one module for each family, and what they share.
//!
//! The sentences a command prints for a human are written in these modules, in both languages
//! (`crate::text`); the reasons of the dispatcher and of a run's end come from `wzdr_core::text`.

pub mod backup;
pub mod board;
pub mod card;
pub mod deliver;
pub mod gesture;
pub mod harness;
pub mod home;
pub mod hook;
pub mod lead;
pub mod note;
pub mod open;
pub mod ops;
pub mod project;
pub mod request;
pub mod role;
pub mod run;
pub mod setting;
pub mod setup;
pub mod skills;
pub mod status;

use crate::text::{pick, tr};
use std::io::Read as _;

use clap::Subcommand;
use serde_json::Value;
use time::OffsetDateTime;

use crate::client::{CliError, Client, Out};
use crate::{fake, serve};

#[derive(Subcommand)]
pub enum Command {
    /// Run the server of the board
    Serve(serve::ServeArgs),
    /// Stop the server
    Stop,
    /// The server's health and what the dispatcher sees
    Status,
    /// Check the sandbox, git and the harnesses of this machine
    Doctor,
    /// Print the user's token
    Token,
    /// Open the board in the browser, signed in: no token in any address
    Open,
    /// Copy the board into `<home>/backups`, whether a server runs or not
    Backup,
    /// Put a backup in the board's place; the board it replaces is kept
    Restore(backup::RestoreArgs),
    /// Register the repository of the current folder as a project
    Init(project::InitArgs),
    /// The projects
    #[command(subcommand)]
    Project(project::ProjectCommand),
    /// The cards, column by column
    Board(board::BoardArgs),
    /// One card: read it, write it, act on it
    #[command(subcommand)]
    Card(card::CardCommand),
    /// Why a card moves or does not
    Why {
        /// The card's number
        id: i64,
    },
    /// The operations pages: harnesses, incidents, consumption, performance, the diagnostic
    #[command(subcommand)]
    Ops(ops::OpsCommand),
    /// The time line: the journal's events, the newest last
    Events(ops::EventsArgs),
    /// The runs, newest first
    Runs(run::RunsArgs),
    /// One run: read it, stop it, write to it
    #[command(subcommand)]
    Run(run::RunCommand),
    /// What somebody waits for from the user
    #[command(subcommand)]
    Request(request::RequestCommand),
    /// The roles agents play
    #[command(subcommand)]
    Role(role::RoleCommand),
    /// What the board does
    #[command(subcommand)]
    Setting(setting::SettingCommand),
    /// The harnesses that run agents
    #[command(subcommand)]
    Harness(harness::HarnessCommand),
    /// Wait until the lead has something to know
    Wait(lead::WaitArgs),
    /// What the lead has not been told yet
    Inbox(lead::InboxArgs),
    /// Set up the installation step by step (or check it with `--status`)
    Setup(setup::SetupArgs),
    /// What the sessions of the tool are told to read
    Skills(skills::SkillsArgs),
    /// What the lead's harness calls
    #[command(subcommand)]
    Lead(lead::LeadCommand),
    /// Ask the user for a gesture only a human can do
    Gesture(gesture::GestureArgs),
    /// What waits for the user, as the home page lists it
    Awaiting,
    /// The user's notepad
    #[command(subcommand)]
    Note(note::NoteCommand),
    /// The runs and the marks of the last hours
    Logbook(home::LogbookArgs),
    /// Hand a file over as a deliverable of a card
    Deliver(deliver::DeliverArgs),
    /// The agent of the fake harness (plan §10.5)
    #[command(hide = true)]
    FakeAgent {
        #[arg(long)]
        resume: Option<String>,
        /// Play one turn of the script and leave, as a harness that takes its messages from a file
        #[arg(long)]
        oneshot: bool,
    },
    /// What a plug-in of a harness runs
    #[command(subcommand, hide = true)]
    Hook(hook::HookCommand),
}

/// What every command works with.
pub struct Context {
    pub url: Option<String>,
    pub out: Out,
}

impl Context {
    pub fn client(&self) -> Result<Client, CliError> {
        Client::from_env(self.url.as_deref())
    }

    /// `GET path`, printed.
    fn get(&self, path: &str, human: &dyn Fn(&Value) -> String) -> Result<(), CliError> {
        let body = self.client()?.get_raw(path)?;
        self.out.body(&body, human)
    }

    /// `method path` with `body`, and the answer printed.
    fn send(
        &self,
        method: &str,
        path: &str,
        body: &Value,
        human: &dyn Fn(&Value) -> String,
    ) -> Result<(), CliError> {
        let answer = self.client()?.send_raw(method, path, body)?;
        self.out.body(&answer, human)
    }
}

pub fn run(context: &Context, command: Command) -> Result<(), CliError> {
    match command {
        Command::Serve(args) => serve::run(&args),
        Command::Stop => serve::stop(),
        Command::Status => status::status(context),
        Command::Doctor => status::doctor(context),
        Command::Token => status::token(context),
        Command::Open => open::run(context),
        Command::Backup => backup::backup(context),
        Command::Restore(args) => backup::restore(context, &args),
        Command::Init(args) => project::init(context, &args),
        Command::Project(command) => project::run(context, command),
        Command::Board(args) => board::board(context, &args),
        Command::Card(command) => card::run(context, command),
        Command::Why { id } => card::why(context, id),
        Command::Ops(command) => ops::run(context, command),
        Command::Events(args) => ops::events(context, &args),
        Command::Runs(args) => run::list(context, &args),
        Command::Run(command) => run::run(context, command),
        Command::Request(command) => request::run(context, command),
        Command::Role(command) => role::run(context, command),
        Command::Setting(command) => setting::run(context, command),
        Command::Harness(command) => harness::run(context, command),
        Command::Setup(args) => setup::run(context, &args),
        Command::Skills(args) => skills::run(context, &args),
        Command::Wait(args) => lead::wait(context, &args),
        Command::Inbox(args) => lead::inbox(context, &args),
        Command::Lead(command) => {
            lead::run(context, command);
            Ok(())
        }
        Command::Gesture(args) => gesture::gesture(context, &args),
        Command::Awaiting => home::awaiting(context),
        Command::Note(command) => note::run(context, command),
        Command::Logbook(args) => home::logbook(context, &args),
        Command::Deliver(args) => deliver::deliver(&context.client()?, &context.out, &args),
        Command::FakeAgent { resume, oneshot: false } => fake::run(context, resume.as_deref()),
        Command::FakeAgent { resume, oneshot: true } => fake::oneshot(context, resume.as_deref()),
        Command::Hook(command) => hook::run(&command),
    }
}

/// `text`, or all of stdin when it is `-`.
fn text_or_stdin(text: &str) -> Result<String, CliError> {
    if text != "-" {
        return Ok(text.to_owned());
    }
    let mut read = String::new();
    std::io::stdin().read_to_string(&mut read).map_err(unreadable_stdin)?;
    Ok(read)
}

fn unreadable_stdin(error: std::io::Error) -> CliError {
    CliError::Usage(tr!(
        "cannot read standard input: {error}",
        "impossible de lire l'entrée standard : {error}"
    ))
}

/// A name as one segment of a path, or one value of a query.
fn encoded(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    // `.` and `..` would be read as folders.
    if !text.is_empty() && !matches!(text, "." | "..") && text.bytes().all(plain) {
        return text.to_owned();
    }
    text.bytes().map(|b| format!("%{b:02X}")).collect()
}

/// A field of an answer as it is written for a human: nothing for `null`.
fn field(value: &Value, name: &str) -> String {
    plain(&value[name])
}

fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// `name: value` for each field that holds something.
fn fields(value: &Value, names: &[&str]) -> String {
    let lines: Vec<String> = names
        .iter()
        .filter(|name| !value[**name].is_null())
        .map(|name| match name.ends_with("_at") {
            true => format!("{name}: {}", instant(&value[*name])),
            false => format!("{name}: {}", field(value, name)),
        })
        .collect();
    lines.join("\n")
}

/// One line for each element of a list, or `none` when it is empty.
fn each(value: &Value, none: &str, line: impl Fn(&Value) -> String) -> String {
    let lines: Vec<String> = value.as_array().into_iter().flatten().map(line).collect();
    if lines.is_empty() { none.to_owned() } else { lines.join("\n") }
}

/// Milliseconds on the wire, local time for a reader (UTC with `--json`, which never calls this).
fn instant(value: &Value) -> String {
    match value.as_i64() {
        Some(ms) => {
            let secs = ms.div_euclid(1000);
            format_instant(secs, local_offset_secs(secs))
        }
        None => plain(value),
    }
}

/// The machine's UTC offset in seconds at `unix_secs` (positive east of UTC).
pub(super) fn local_offset_secs(unix_secs: i64) -> i64 {
    let t: libc::time_t = unix_secs;
    // SAFETY: `localtime_r` is thread-safe and writes only into `tm` while reading `t`.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ptr = unsafe { libc::localtime_r(&t, &mut tm) };
    if ptr.is_null() { 0 } else { tm.tm_gmtoff }
}

/// The machine's current UTC offset in minutes (positive east of UTC).
pub(super) fn local_tz_offset_minutes() -> i32 {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0);
    i32::try_from(local_offset_secs(now_secs) / 60).unwrap_or(0)
}

fn format_instant(unix_secs: i64, offset_secs: i64) -> String {
    let Some(t) = OffsetDateTime::from_unix_timestamp(unix_secs.saturating_add(offset_secs)).ok()
    else {
        return unix_secs.to_string();
    };
    let zone = if offset_secs == 0 {
        "UTC".to_owned()
    } else {
        let sign = if offset_secs >= 0 { '+' } else { '-' };
        let abs = offset_secs.unsigned_abs();
        format!("{sign}{:02}:{:02}", abs / 3600, (abs % 3600) / 60)
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {zone}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// The line of a card in a list.
fn card_line(card: &Value) -> String {
    // A card on a repository more of its project says which, after its title.
    let repo = match card["repo"].as_str() {
        Some(name) => format!(" [{name}]"),
        None => String::new(),
    };
    let mut line = format!(
        "#{} [{}] {}{repo} ({})",
        field(card, "id"),
        field(card, "status"),
        field(card, "title"),
        field(card, "priority")
    );
    for (name, label) in [
        ("assignee", pick("for", "pour")),
        ("reviewer", pick("review", "relecture")),
        ("review_state", "verdict"),
    ] {
        if !card[name].is_null() {
            line.push_str(&format!(" · {label} {}", field(card, name)));
        }
    }
    if !card["gesture_for"].is_null() {
        let asking = field(card, "gesture_for");
        line.push_str(&tr!(" · gesture for #{asking}", " · geste pour #{asking}"));
    }
    if card["proposal"] == "open" {
        line.push_str(pick(" · proposal", " · proposition"));
    }
    if !card["frozen"].is_null() {
        line.push_str(pick(" · frozen", " · gelée"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_formats_with_offset_when_not_utc() {
        let ts = 1_700_000_000_000_i64; // 2023-11-14 22:13:20 UTC
        // Paris winter (+01:00) -> 2023-11-14 23:13:20 +01:00
        assert_eq!(format_instant(ts / 1000, 3600), "2023-11-14 23:13:20 +01:00");
        // Paris next day (+02:00) -> 2023-11-15 00:13:20 +02:00
        assert_eq!(format_instant(ts / 1000, 7200), "2023-11-15 00:13:20 +02:00");
        // UTC -> unchanged
        assert_eq!(format_instant(ts / 1000, 0), "2023-11-14 22:13:20 UTC");
    }
}
