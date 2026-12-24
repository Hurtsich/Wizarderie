//! `wzdr fake-agent` (plan §10.5): the agent of the tests. It does what its card's description says,
//! with the run's token, and prints the lines the fake harness reads.
//!
//! The script is one action a line after a line `fake:`, until a blank line. A line `next` cuts
//! the script in parts: launch `n` of a card plays part `n`, and the last part again beyond; a
//! script without `next` is one part. One script serves both duties of a card: a work run skips
//! `review`, a review run skips `commit`, `runs` and `move`.
//!
//! As with a harness, nothing happens between two turns: `turn` ends one and the script goes on at
//! the next message. A message received during a turn is heard and starts none.

use std::io::{BufRead as _, Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use wzdr_harness::fake::FAKE_EVENT_PREFIX;
use wzdr_harness::steer;

use crate::client::{CliError, Client};
use crate::cmd::Context;

#[derive(Debug, PartialEq)]
enum Action {
    Commit {
        file: String,
        text: String,
    },
    Comment(String),
    Move(String),
    Review {
        verdict: String,
        text: String,
    },
    Ask(String),
    /// A request from a source (`kind`, `text`, `form`), frozen.
    AskForm(String),
    /// A gesture with this title, frozen.
    Gesture(String),
    /// The answer of this request, applied.
    Applied(i64),
    Sleep(u64),
    Turn,
    Exit(i32),
    AuthFail,
    Limit(i64),
    /// The named tool is refused; the script goes on, as a model would.
    Blocked(String),
    /// Emits a `quota` event for the named window.
    Quota {
        name: String,
        used: f64,
        status: Option<String>,
    },
    /// Drains the inbox repeatedly until a message containing this text is heard (`--oneshot`).
    UntilHeard(String),
    /// The agent's words.
    Says(String),
    /// A command of the shell, run in the worktree, with its answer.
    Runs(String),
}

impl Action {
    /// Whether the action says itself what it does, in the harness's own events.
    fn speaks(&self) -> bool {
        matches!(self, Action::Commit { .. } | Action::Says(_) | Action::Runs(_))
    }
}

fn action(line: &str) -> Option<Action> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    let (first, others) = rest.split_once(' ').unwrap_or((rest, ""));
    let named = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    Some(match word {
        "commit" => Action::Commit { file: named(first)?, text: named(others.trim())? },
        "comment" => Action::Comment(named(rest)?),
        "move" => Action::Move(named(rest)?),
        "review" => Action::Review { verdict: named(first)?, text: others.trim().to_owned() },
        "ask" => Action::Ask(named(rest)?),
        "ask-form" => Action::AskForm(named(rest)?),
        "gesture" => Action::Gesture(named(rest)?),
        "applied" => Action::Applied(rest.parse().ok()?),
        "sleep" => Action::Sleep(rest.parse().ok()?),
        "turn" if rest.is_empty() => Action::Turn,
        "exit" => Action::Exit(rest.parse().ok()?),
        "auth-fail" if rest.is_empty() => Action::AuthFail,
        "limit" => Action::Limit(rest.parse().ok()?),
        "blocked" => Action::Blocked(named(rest)?),
        "quota" => {
            let name = named(first)?;
            let (used_str, status_str) =
                others.trim().split_once(' ').unwrap_or((others.trim(), ""));
            let used = used_str.parse::<f64>().ok()?;
            let status = named(status_str.trim());
            Action::Quota { name, used, status }
        }
        "until-heard" => Action::UntilHeard(named(rest)?),
        "says" => Action::Says(named(rest)?),
        "runs" => Action::Runs(named(rest)?),
        _ => return None,
    })
}

/// The actions of a description for launch `launch` (1-based); a line that is none is returned as
/// it is.
fn script_for_launch(description: &str, launch: usize) -> Vec<Result<Action, String>> {
    let mut lines = description.lines().map(str::trim);
    if !lines.any(|line| line == "fake:") {
        return Vec::new();
    }
    let mut parts: Vec<Vec<Result<Action, String>>> = vec![Vec::new()];
    for line in lines.take_while(|line| !line.is_empty()) {
        if line == "next" {
            parts.push(Vec::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(action(line).ok_or_else(|| line.to_owned()));
        }
    }
    let index = launch.saturating_sub(1).min(parts.len().saturating_sub(1));
    parts.swap_remove(index)
}

fn card_script(client: &Client, card: i64) -> Result<Vec<Result<Action, String>>, CliError> {
    let description = client.get(&format!("/api/cards/{card}"))?["description"].clone();
    let runs = client.get(&format!("/api/cards/{card}/runs"))?;
    let launch = runs.as_array().map_or(1, Vec::len);
    Ok(script_for_launch(description.as_str().unwrap_or_default(), launch))
}

fn say(event: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{FAKE_EVENT_PREFIX}{event}");
    let _ = out.flush();
}

fn activity(summary: &str) {
    say(&json!({"event": "activity", "summary": summary}));
}

fn turn_ended() {
    say(&json!({"event": "turn_ended", "ok": true}));
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// The agent's own `git`, in its worktree: the part a model's shell plays.
fn git(args: &[&str]) -> Result<(), String> {
    let out = Command::new("git").args(args).output().map_err(|e| e.to_string())?;
    match out.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
    }
}

/// A call and its answer, around what the tool does.
fn call(mut event: Value, does: impl FnOnce() -> (String, bool)) {
    static CALLS: AtomicU32 = AtomicU32::new(1);
    let id = CALLS.fetch_add(1, Ordering::Relaxed).to_string();
    event["id"] = json!(id);
    say(&event);
    let (output, ok) = does();
    say(&json!({"event": "answers", "id": id, "output": output, "ok": ok}));
}

fn shell(command: &str) -> (String, bool) {
    match Command::new("sh").args(["-c", command]).stdin(Stdio::null()).output() {
        Ok(out) => {
            let said = [out.stdout, out.stderr].concat();
            (String::from_utf8_lossy(&said).into_owned(), out.status.success())
        }
        Err(error) => (error.to_string(), false),
    }
}

fn commit(file: &str, text: &str) -> Result<(), String> {
    if let Some(folder) = Path::new(file).parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    // Appended, so that a script played again still has something to commit.
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut held| writeln!(held, "{text}"))
        .map_err(|e| e.to_string())?;
    git(&["add", "--", file])?;
    git(&["commit", "-qm", text])
}

/// How the script goes on after an action.
enum Next {
    On,
    /// The process ends here, with this code.
    Leave(i32),
}

fn perform(action: &Action, client: &Client, card: i64, review: bool) -> Result<Next, String> {
    let post = |what: &str, body: Value| -> Result<Next, String> {
        let path = format!("/api/cards/{card}/{what}");
        client.send("POST", &path, &body).map_err(|e| e.to_string())?;
        Ok(Next::On)
    };
    match action {
        Action::Commit { .. } | Action::Runs(_) | Action::Move(_) if review => Ok(Next::On),
        Action::Review { .. } if !review => Ok(Next::On),
        Action::Commit { file, text } => {
            let mut done = Ok(());
            call(json!({"event": "edits", "path": file}), || {
                done = commit(file, text);
                (done.clone().err().unwrap_or_default(), done.is_ok())
            });
            done.map(|()| Next::On)
        }
        Action::Says(text) => {
            say(&json!({"event": "says", "text": text}));
            Ok(Next::On)
        }
        Action::Runs(command) => {
            call(json!({"event": "runs", "command": command}), || shell(command));
            Ok(Next::On)
        }
        Action::Comment(text) => post("comments", json!({"body": text})),
        Action::Move(column) => post("move", json!({"to": column})),
        Action::Review { verdict, text } => {
            let comment = Some(text).filter(|t| !t.is_empty());
            post("review", json!({"verdict": verdict, "comment": comment}))
        }
        // Frozen on the question, as an agent's skill has it.
        Action::Ask(text) => {
            post("requests", json!({"kind": "validation", "text": text, "freeze": true}))
        }
        Action::AskForm(source) => {
            let mut body: Value =
                serde_json::from_str(source).map_err(|e| format!("`ask-form` is no JSON: {e}"))?;
            body["freeze"] = json!(true);
            post("requests", body)
        }
        Action::Gesture(title) => post(
            "gestures",
            json!({"title": title, "description": "The fake agent asks for this.", "freeze": true}),
        ),
        Action::Applied(request) => {
            let path = format!("/api/requests/{request}/applied");
            client.send("POST", &path, &json!({})).map_err(|e| e.to_string())?;
            Ok(Next::On)
        }
        Action::Sleep(ms) => {
            std::thread::sleep(Duration::from_millis(*ms));
            Ok(Next::On)
        }
        // Played by the script, which holds the input.
        Action::Turn => Ok(Next::On),
        Action::Exit(code) => Ok(Next::Leave(*code)),
        Action::AuthFail => {
            say(&json!({"event": "error", "kind": "auth", "detail": "the script says so"}));
            Ok(Next::Leave(1))
        }
        Action::Blocked(tool) => {
            say(&json!({"event": "blocked", "tool": tool, "reason": "the script says so"}));
            Ok(Next::On)
        }
        Action::Limit(secs) => {
            let reset_at = now_ms().saturating_add(secs.saturating_mul(1000));
            say(&json!({
                "event": "error", "kind": "limit", "detail": "the script says so",
                "reset_at": reset_at,
            }));
            Ok(Next::Leave(1))
        }
        Action::Quota { name, used, status } => {
            say(&json!({
                "event": "quota",
                "name": name,
                "used": used,
                "status": status,
            }));
            Ok(Next::On)
        }
        Action::UntilHeard(_) => Ok(Next::On),
    }
}

/// Reads the input to its end, saying each message and passing the word that one came.
fn listen() -> Receiver<()> {
    let (heard, messages) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let message = serde_json::from_str::<Value>(&line).unwrap_or_default();
            let text = message["text"].as_str().unwrap_or(&line);
            activity(&format!("message: {text}"));
            if heard.send(()).is_err() {
                break;
            }
        }
    });
    messages
}

/// Ends the turn. What was heard while it ran starts no other.
fn end_turn(messages: &Receiver<()>) {
    while messages.try_recv().is_ok() {}
    turn_ended();
}

pub fn run(context: &Context, resume: Option<&str>) -> Result<(), CliError> {
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    let card: i64 = variable("WZDR_CARD")
        .parse()
        .map_err(|_| CliError::Usage("`fake-agent` is started by a run: no `WZDR_CARD`".into()))?;
    let review = variable("WZDR_KIND") == "review";
    let session = resume.map_or_else(|| format!("fake-{}", variable("WZDR_RUN")), str::to_owned);
    say(&json!({"event": "started", "session": session}));

    let messages = listen();

    let client = context.client()?;
    for step in card_script(&client, card)? {
        let outcome = match &step {
            Ok(action) => {
                if !action.speaks() {
                    activity(&format!("{action:?}"));
                }
                if *action == Action::Turn {
                    end_turn(&messages);
                    // The input closed: nobody will start another turn.
                    if messages.recv().is_err() {
                        return Ok(());
                    }
                }
                perform(action, &client, card, review)
            }
            Err(line) => Err(format!("`{line}` is no action")),
        };
        match outcome {
            Ok(Next::On) => {}
            Ok(Next::Leave(0)) => return Ok(()),
            // The exit asked for, which is not one of the command line's.
            Ok(Next::Leave(code)) => std::process::exit(code),
            // A refusal is heard and the script goes on, as a model would.
            Err(reason) => activity(&format!("refused: {reason}")),
        }
    }
    end_turn(&messages);
    // Each further message is answered by a turn of its own.
    while messages.recv().is_ok() {
        turn_ended();
    }
    Ok(())
}

/// Where the turns played by the processes of a run are counted: its temporary folder, which they
/// share.
fn turns_file() -> std::path::PathBuf {
    let run = std::env::var("WZDR_RUN").unwrap_or_default();
    std::env::temp_dir().join(format!("wzdr-fake-turns-{run}"))
}

/// What the inbox holds, said as an activity and returned so a step can wait on a line.
fn hear(inbox: &Option<std::path::PathBuf>) -> Vec<String> {
    let heard = inbox.as_deref().and_then(|path| steer::drain(path).ok()).unwrap_or_default();
    if !heard.is_empty() {
        activity(&format!("message: {}", steer::block(&heard)));
    }
    heard
}

/// `fake-agent --oneshot`: one turn of the script, then the process leaves, as Hermes and `agy` do.
/// The turn is the one after the last that was played, counted in a file of the run's temporary
/// folder; a process that is not a resumed one starts the run's script over.
pub fn oneshot(context: &Context, resume: Option<&str>) -> Result<(), CliError> {
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    let card: i64 = variable("WZDR_CARD")
        .parse()
        .map_err(|_| CliError::Usage("`fake-agent` is started by a run: no `WZDR_CARD`".into()))?;
    let review = variable("WZDR_KIND") == "review";
    let session = resume.map_or_else(|| format!("fake-{}", variable("WZDR_RUN")), str::to_owned);
    say(&json!({"event": "started", "session": session}));

    // A harness that is not told on its input finds it closed: read to its end, at once.
    let mut input = Vec::new();
    let _ = std::io::stdin().lock().read_to_end(&mut input);
    activity(&format!("input: {} bytes", input.len()));

    let counted = turns_file();
    let played: usize = match resume {
        Some(_) => std::fs::read_to_string(&counted).ok().and_then(|n| n.trim().parse().ok()),
        None => None,
    }
    .unwrap_or(0);
    let inbox = std::env::var_os(steer::INBOX_VAR).map(std::path::PathBuf::from);

    let client = context.client()?;
    let mut turn = 0;
    for step in card_script(&client, card)? {
        if matches!(step, Ok(Action::Turn)) {
            turn += 1;
            continue;
        }
        match turn.cmp(&played) {
            std::cmp::Ordering::Less => continue,
            std::cmp::Ordering::Greater => break,
            std::cmp::Ordering::Equal => {}
        }
        let mut drained = hear(&inbox);
        let outcome = match &step {
            Ok(Action::UntilHeard(needle)) => {
                activity(&format!("{:?}", Action::UntilHeard(needle.clone())));
                let deadline = std::time::Instant::now() + Duration::from_secs(60);
                while !drained.iter().any(|said| said.contains(needle.as_str())) {
                    if std::time::Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    drained = hear(&inbox);
                }
                if drained.iter().any(|said| said.contains(needle.as_str())) {
                    Ok(Next::On)
                } else {
                    Err(format!("timed out waiting for `{needle}`"))
                }
            }
            Ok(action) => {
                if !action.speaks() {
                    activity(&format!("{action:?}"));
                }
                perform(action, &client, card, review)
            }
            Err(line) => Err(format!("`{line}` is no action")),
        };
        match outcome {
            Ok(Next::On) => {}
            Ok(Next::Leave(0)) => return Ok(()),
            Ok(Next::Leave(code)) => std::process::exit(code),
            Err(reason) => activity(&format!("refused: {reason}")),
        }
    }
    hear(&inbox);
    std::fs::write(&counted, (played + 1).to_string())
        .map_err(|e| CliError::Usage(format!("cannot count the turn: {e}")))?;
    turn_ended();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(description: &str) -> Vec<Result<Action, String>> {
        script_for_launch(description, 1)
    }

    #[test]
    fn a_script_is_the_lines_after_fake_until_a_blank_one() {
        let description = "Do this.\n\nfake:\n  commit a.txt hello world\n  review changes not \
                           yet\n  turn\n  dance\n\ncomment never read\n";
        assert_eq!(
            script(description),
            [
                Ok(Action::Commit { file: "a.txt".into(), text: "hello world".into() }),
                Ok(Action::Review { verdict: "changes".into(), text: "not yet".into() }),
                Ok(Action::Turn),
                Err("dance".to_owned()),
            ]
        );
        assert!(script("commit a.txt hello").is_empty());
    }

    #[test]
    fn the_actions_of_a_form_a_gesture_and_a_mark_are_read() {
        let description = "fake:\n  ask-form {\"kind\": \"validation\", \"text\": \"ok?\"}\n  \
                           gesture Install the library\n  applied 4\n  until-heard note 12\n  \
                           says I look\n  runs make check\n  applied x\n  gesture\n";
        assert_eq!(
            script(description),
            [
                Ok(Action::AskForm("{\"kind\": \"validation\", \"text\": \"ok?\"}".into())),
                Ok(Action::Gesture("Install the library".into())),
                Ok(Action::Applied(4)),
                Ok(Action::UntilHeard("note 12".into())),
                Ok(Action::Says("I look".into())),
                Ok(Action::Runs("make check".into())),
                Err("applied x".to_owned()),
                Err("gesture".to_owned()),
            ]
        );
    }

    #[test]
    fn next_cuts_a_script_in_parts_and_repeats_the_last_beyond() {
        let description =
            "fake:\n  comment first\n  next\n  comment second\n  next\n  comment third\n";
        assert_eq!(script_for_launch(description, 1), [Ok(Action::Comment("first".into()))]);
        assert_eq!(script_for_launch(description, 2), [Ok(Action::Comment("second".into()))]);
        assert_eq!(script_for_launch(description, 3), [Ok(Action::Comment("third".into()))]);
        assert_eq!(script_for_launch(description, 4), [Ok(Action::Comment("third".into()))]);

        let whole = "fake:\n  comment only\n";
        assert_eq!(script_for_launch(whole, 1), [Ok(Action::Comment("only".into()))]);
        assert_eq!(script_for_launch(whole, 2), [Ok(Action::Comment("only".into()))]);
    }
}
