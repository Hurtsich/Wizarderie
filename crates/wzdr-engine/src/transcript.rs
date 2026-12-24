//! A run's log read through its adapter: the same reading as the supervisor's, done again.

use std::fs;
use std::io::ErrorKind;

use wzdr_core::error::Error;
use wzdr_core::model::{Card, Project, Run, RunId, RunKind};
use wzdr_core::transcript::{Places, Reader, Transcript};
use wzdr_git::Repo;
use wzdr_harness::{ParseState, SessionError, SessionEvent};

use crate::ctx::Ctx;

pub(crate) fn transcript(ctx: &Ctx, id: RunId) -> Result<Transcript, Error> {
    let run = ctx.store.run(id)?;
    let path = ctx.run_dir(id).join("log.jsonl");
    let content = match fs::read(&path) {
        Ok(content) => content,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Transcript::default()),
        Err(e) => return Err(Error::Internal(format!("cannot read {}: {e}", path.display()))),
    };
    let card = ctx.store.card(run.card_id)?;
    let project = ctx.project_of(&card)?;
    let adapter = run.harness.as_deref().filter(|_| run.kind != RunKind::Merge);
    let adapter = adapter.and_then(|id| ctx.harnesses.get(id));
    let mut reader = Reader::new(places(ctx, &project, &card, &run));
    let mut state = ParseState::new();
    let text = String::from_utf8_lossy(&content);
    for line in text.lines() {
        // A merge has no session: its log is what the project's check printed.
        let Some(adapter) = adapter else {
            reader.printed(line);
            continue;
        };
        let events = adapter.parse(line, &mut state);
        if events.is_empty() && !is_event(line) && !adapter.chatter(line) {
            reader.printed(line);
        }
        for event in events {
            match event {
                SessionEvent::Step(step) => reader.step(step),
                SessionEvent::TurnEnded { .. } => reader.turn(),
                SessionEvent::Error(
                    SessionError::Auth(text) | SessionError::Limit(text) | SessionError::Api(text),
                ) => reader.trouble(&text),
                _ => {}
            }
        }
    }
    Ok(reader.finish())
}

/// Whether a line is one of a harness's events, which no adapter had to say anything of.
fn is_event(line: &str) -> bool {
    line.starts_with('{') || line.starts_with(wzdr_harness::fake::FAKE_EVENT_PREFIX)
}

/// Where the run works: the folders its files are told from.
pub(crate) fn places(ctx: &Ctx, project: &Project, card: &Card, run: &Run) -> Places {
    let at = std::path::Path::new(&project.repo);
    let root =
        Repo::open(at, &project.main_branch).map_or(at.to_owned(), |repo| repo.root().to_owned());
    let folders = [
        root.join(".worktrees").join(format!("card-{}", card.id)),
        ctx.home.join("review").join(format!("review-{}", card.id)),
        ctx.run_dir(run.id),
    ];
    Places {
        roots: folders.iter().map(|folder| folder.display().to_string()).collect(),
        check: project.verify_cmd.clone(),
    }
}
