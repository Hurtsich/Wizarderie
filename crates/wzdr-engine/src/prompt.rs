//! The first message of a session, assembled from fixed parts (plan §10.6).

use std::fmt::Write as _;

use wzdr_core::model::{Card, Comment, Duty, Role, RunKind};

/// A skill named to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRef {
    pub name: String,
    pub path: String,
    /// The front-matter's `read`: `always` or `when <case>`.
    pub read: String,
}

/// A file of the run's context folder that is not a skill: what it holds, where, and when to read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    /// « The project's specification, version 3 ».
    pub what: String,
    pub path: String,
    /// What follows « Read it »: « when the card refers to it ».
    pub read: String,
}

/// Who you are, the card and its comments, how to act, the skills by path, and for a resumed
/// session what happened since.
pub fn first_message(
    card: &Card,
    comments: &[Comment],
    role: &Role,
    kind: RunKind,
    skills: &[SkillRef],
    context: &[ContextFile],
    resumed: Option<&str>,
) -> String {
    let mut text = String::new();
    let id = card.id;
    let doing = match kind {
        RunKind::Review => "reviewing",
        RunKind::Work | RunKind::Merge => "working on",
    };
    // Writing to a `String` cannot fail.
    let _ = writeln!(text, "You are the `{}` role, {doing} card #{id}: {}", role.name, card.title);

    if let Some(reason) = resumed {
        let _ = write!(text, "\n## Since your last session\n\n{}\n", reason.trim());
    }

    let description = card.description.trim();
    let _ = write!(
        text,
        "\n## The card\n\n{}\n",
        if description.is_empty() { "(no description)" } else { description }
    );

    if !comments.is_empty() {
        text.push_str("\n## Comments, oldest first\n");
        for comment in comments {
            let _ = write!(text, "\n**{}**: {}\n", comment.author, comment.body.trim());
        }
    }

    text.push_str("\n## How to act\n\n");
    let _ = writeln!(text, "- `wzdr card show {id}` reads the card again.");
    let _ =
        writeln!(text, "- `wzdr card comment {id} -` says what you did, how, and what is left.");
    match role.duty {
        Duty::Work => {
            let _ = writeln!(
                text,
                "- `wzdr card move {id} review` hands the card over, once your work is committed \
                 and checked."
            );
        }
        Duty::Review => {
            let _ = writeln!(
                text,
                "- `wzdr card review {id} approve|changes -m <text>` records your one verdict."
            );
        }
    }
    let _ = writeln!(
        text,
        "- `wzdr request ask {id} --source <file> --freeze` (the file holds the text, the kind and the \
         form), or `wzdr request ask {id} <text> --kind decision|validation --option <label>... \
         --recommend <n> --freeze`, asks the user instead of guessing (a decision, a trial, a validation); \
         `wzdr gesture {id} <title> -d <text> --freeze` asks for what only a human can do; \
         `wzdr request applied <id> -m <note>` says what you did with an answer. The `asking` \
         skill says which one and how."
    );
    text.push_str("\nEnd your turn only once the card is handed over, or a request is asked.\n");

    if !context.is_empty() {
        text.push_str("\n## Context\n\n");
        for file in context {
            let _ = writeln!(text, "- {}: `{}`. Read it {}.", file.what, file.path, file.read);
        }
    }

    if !skills.is_empty() {
        text.push_str("\n## Skills\n\n");
        text.push_str(&skills_section(skills));
    }
    text
}

/// The lines under « Skills », to the end of the message; empty when there is no skill.
/// `wzdr skills --role` prints the same text for the skills installed in the tool's home.
pub fn skills_section(skills: &[SkillRef]) -> String {
    let mut text = String::new();
    for skill in skills {
        let when = match skill.read.strip_prefix("when ") {
            Some(case) => format!("Read it when {case}, not before."),
            None => "Read it now, before you start.".to_owned(),
        };
        let _ = writeln!(text, "- {}: `{}`. {when}", skill.name, skill.path);
    }
    text
}
