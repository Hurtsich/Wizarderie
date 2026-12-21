//! Every sentence the command line and the page print about a decision (GC9).

use time::OffsetDateTime;

use crate::model::{CardId, EndCause, FieldValue, Request, RunKind, Timestamp};
use crate::rules::NONE_OF_THESE;
use crate::snapshot::Why;

/// Each cause is written once: as the phrase other sentences hold, and as a sentence of its own.
macro_rules! causes {
    ($($cause:ident => $phrase:literal, $french:literal;)*) => {
        fn phrase(cause: EndCause) -> &'static str {
            match cause {
                $(EndCause::$cause => $phrase,)*
            }
        }

        impl EndCause {
            pub fn sentence(&self) -> &'static str {
                match self {
                    $(EndCause::$cause => concat!("The run ended: ", $phrase, "."),)*
                }
            }

            /// The same sentence, for a reader who asked for French (the command line).
            pub fn french_sentence(&self) -> &'static str {
                match self {
                    $(EndCause::$cause => concat!("La passe s'est terminée : ", $french, "."),)*
                }
            }
        }
    };
}

causes! {
    Delivered => "its work was delivered", "son travail a été livré";
    Asked => "the agent asked the user and stopped", "l'agent a interrogé l'utilisateur et s'est arrêté";
    Merged => "the branch was merged", "la branche a été fusionnée";
    NothingToMerge => "there was nothing to merge", "il n'y avait rien à fusionner";
    HarnessAuth => "the provider refused the harness's credentials", "le fournisseur a refusé les identifiants du harnais";
    HarnessLimit => "the harness reached its usage limit", "le harnais a atteint sa limite d'usage";
    HarnessError => "the harness failed", "le harnais a échoué";
    SandboxUnavailable => "the sandbox could not be set up", "le bac à sable n'a pas pu être mis en place";
    Workspace => "the workspace could not be used", "l'espace de travail n'a pas pu être utilisé";
    Launch => "the harness could not be started", "le harnais n'a pas pu être lancé";
    Timeout => "it went past its time limit", "elle a dépassé sa limite de temps";
    MainMoved => "the main branch kept moving", "la branche principale n'a pas cessé d'avancer";
    Internal => "the tool itself failed", "l'outil lui-même a échoué";
    NoDelivery => "the session ended without delivering or asking anything", "la session s'est terminée sans rien livrer ni demander";
    Blocked => "a tool it needed was refused", "un outil nécessaire a été refusé";
    RebaseConflict => "the branch conflicts with the main branch", "la branche est en conflit avec la branche principale";
    VerifyFailed => "the project's check failed", "la vérification du projet a échoué";
    DirtyWorktree => "the worktree has uncommitted changes", "l'arbre de travail a des changements non commités";
    ShaMismatch => "the branch moved after its validation", "la branche a bougé après sa validation";
    ByHuman => "it was stopped on request", "elle a été arrêtée sur demande";
    Recalled => "the card left the state the run was for", "la carte a quitté l'état pour lequel la passe tournait";
    ServerShutdown => "the server stopped", "le serveur s'est arrêté";
    Frozen => "its card was frozen", "la carte a été gelée";
}

/// A field's value as a word: a number as a number, a tick as yes or no.
fn value_words(value: &FieldValue, french: bool) -> String {
    match value {
        FieldValue::Check(true) => if french { "oui" } else { "yes" }.to_owned(),
        FieldValue::Check(false) => if french { "non" } else { "no" }.to_owned(),
        FieldValue::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{n:.0}"),
        FieldValue::Number(n) => n.to_string(),
        FieldValue::Text(text) => text.clone(),
    }
}

/// The answer of a request as a sentence, the one a relaunched agent is told and `wzdr request show`
/// prints: the chosen option's label (its id when the form has no such option, « none of the options »
/// for `none`, the verdict's word), each value as `<label>: <value>`, then the text, joined by ` — `.
/// Empty when the request has no answer.
pub fn answer_words(request: &Request) -> String {
    answer_words_in(request, false)
}

/// [`answer_words`] for a reader who asked for French (the command line); what people wrote stays.
pub fn answer_words_in(request: &Request, french: bool) -> String {
    let Some(answer) = &request.answer else { return String::new() };
    let mut parts: Vec<String> = Vec::new();
    if let Some(choice) = answer.choice.as_deref() {
        let label = request.form.options.iter().find(|o| o.id == choice).map(|o| o.label.as_str());
        parts.push(match label {
            Some(label) => label.to_owned(),
            None if choice == NONE_OF_THESE && french => "aucune des options".to_owned(),
            None if choice == NONE_OF_THESE => "none of the options".to_owned(),
            None => choice.to_owned(),
        });
    }
    for (key, value) in &answer.values {
        let label =
            request.form.fields.iter().find(|f| f.id == *key).map_or(key.as_str(), |f| &f.label);
        let colon = if french { " : " } else { ": " };
        parts.push(format!("{label}{colon}{}", value_words(value, french)));
    }
    if let Some(text) = answer.text.as_deref().filter(|t| !t.trim().is_empty()) {
        parts.push(text.to_owned());
    }
    parts.join(" — ")
}

/// An instant, in UTC.
fn instant(at: Timestamp) -> String {
    let Ok(t) = OffsetDateTime::from_unix_timestamp(at.div_euclid(1000)) else {
        return format!("{at} ms");
    };
    let (year, month, day) = (t.year(), u8::from(t.month()), t.day());
    let (hour, minute, second) = (t.hour(), t.minute(), t.second());
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// Somebody else's text on one line, without the period that would end the sentence holding it.
fn flat(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.trim_end_matches('.').to_owned()
}

fn numbers(cards: &[CardId]) -> String {
    let list: Vec<String> = cards.iter().map(ToString::to_string).collect();
    let word = if cards.len() == 1 { "card" } else { "cards" };
    format!("{word} {}", list.join(", "))
}

impl Why {
    /// One sentence that names what holds the card.
    pub fn sentence(&self) -> String {
        match self {
            Why::WillLaunch { kind, role, instance } => {
                let what = match kind {
                    RunKind::Work => "work",
                    RunKind::Review => "a review",
                    RunKind::Merge => "the merge of its branch",
                };
                match (role, instance) {
                    (Some(role), Some(instance)) => {
                        format!("Starts at the next tick: {what} by {role}-{instance}.")
                    }
                    _ => format!("Starts at the next tick: {what}."),
                }
            }
            Why::Backlog => "Waits in the backlog until it is moved to `todo`.".into(),
            Why::Proposal => "Waits for the lead or the user to accept the proposal.".into(),
            Why::Paused => "Waits: dispatching is paused.".into(),
            Why::Merged { sha } => format!("Is merged as {sha}."),
            Why::NothingToMerge => "Is done and had nothing to merge.".into(),
            Why::Frozen { by, reason, until_cards, until_request } => {
                let mut until = Vec::new();
                if !until_cards.is_empty() {
                    until.push(numbers(until_cards));
                }
                if let Some(request) = until_request {
                    until.push(format!("request {request}"));
                }
                let until = match until.is_empty() {
                    true => String::new(),
                    false => format!(" (until {})", until.join(" and ")),
                };
                format!("Is frozen by {by}{until}: {}.", flat(reason))
            }
            Why::Running { run, kind, who, since } => {
                let since = instant(*since);
                match kind {
                    RunKind::Work => format!("Is worked on by {who} since {since} (run {run})."),
                    RunKind::Review => format!("Is reviewed by {who} since {since} (run {run})."),
                    RunKind::Merge => format!("Is being merged since {since} (run {run})."),
                }
            }
            Why::AwaitingAnswer { request } => {
                format!("Waits for the user's answer to request {request}.")
            }
            Why::NoAssignee => {
                "Has no assignee: name a role of duty work, `user` or `lead`.".into()
            }
            Why::AssigneeActs { who } => {
                format!("Is for `{who}` to work on: no agent is started.")
            }
            Why::RoleUnknown { role } => {
                format!("Names the role `{role}`, which does not exist for this duty.")
            }
            Why::RoleInactive { role } => format!("Waits: the role `{role}` is disabled."),
            Why::NoReviewer => "Has no reviewer: no review role is active.".into(),
            Why::NoIndependentReviewer { author_harness } => format!(
                "Has no independent reviewer: `review.cross_harness` is `require` and the author \
                 ran on `{author_harness}`."
            ),
            Why::ReviewerActs { who } => {
                format!("Is for `{who}` to review: no agent is started.")
            }
            Why::HarnessUnavailable { harness, detail } => {
                format!("Waits: the harness `{harness}` is unavailable ({}).", flat(detail))
            }
            Why::HarnessSuspended { harness, cause, since, next_trial_at } => format!(
                "Waits: the harness `{harness}` is suspended since {} because {}, with a trial \
                 due at {}.",
                instant(*since),
                phrase(*cause),
                instant(*next_trial_at)
            ),
            Why::SandboxUnavailable { detail } => {
                format!("Waits: the sandbox is unavailable ({}).", flat(detail))
            }
            Why::NetworkRule { role, harness } => format!(
                "Cannot start: the role `{role}` has no network and the harness `{harness}` \
                 needs it."
            ),
            Why::RoleAtCap { role, cap } => {
                format!("Waits for an instance of `{role}`: its cap of {cap} is reached.")
            }
            Why::BoardAtCap { cap, ahead } => format!(
                "Waits for a slot of the board: its cap of {cap} is reached by {}.",
                numbers(ahead)
            ),
            Why::RetryScheduled { at, after } => {
                format!("Is tried again at {}, because {}.", instant(*at), phrase(*after))
            }
            Why::AlreadyRan { run, cause } => format!(
                "Had its run for this entry (run {run}: {}): relaunch it to try again.",
                phrase(*cause)
            ),
            Why::ReworkCapReached { rounds } => format!(
                "Was sent back {rounds} times: someone has to look at it, then relaunch it."
            ),
            Why::AwaitingValidation { approved_by, delegation } => {
                let who = if *delegation { "the user or the lead" } else { "the user" };
                format!("Is approved by {approved_by} and waits to be validated by {who}.")
            }
            Why::MergeQueued { behind } => format!("Waits for the merge of card {behind}."),
            Why::ProjectNotReady { detail } => {
                format!("Waits: the project is not ready ({}).", flat(detail))
            }
        }
    }
}

/// Why a harness the board knows nothing of cannot be used.
pub(crate) fn no_adapter() -> String {
    "no adapter has this name".into()
}

/// The texts of the lead's digest (§11.3). The card is named by the digest's line.
pub(crate) mod notice {
    use super::{flat, instant, phrase};
    use crate::model::{EndCause, RunId, Timestamp};

    /// The most of an agent's own words one line holds.
    const QUOTE: usize = 200;

    pub(crate) fn run_failed(run: Option<RunId>, cause: EndCause) -> String {
        let run = run.map(|id| format!(" {id}")).unwrap_or_default();
        format!("run{run} failed ({}): relaunch the card once the cause is gone", phrase(cause))
    }

    /// The note names the tools first, so that the cut leaves them.
    pub(crate) fn run_blocked(run: Option<RunId>, note: &str) -> String {
        let run = run.map(|id| format!(" {id}")).unwrap_or_default();
        format!("run{run} blocked ({}): relaunch the card once the cause is gone", quote(note))
    }

    /// Words from outside the board, on one line and cut.
    fn quote(text: &str) -> String {
        let mut quote = flat(text);
        if let Some((end, _)) = quote.char_indices().nth(QUOTE) {
            quote.truncate(end);
            quote.push('…');
        }
        quote
    }

    pub(crate) fn worktree_kept() -> String {
        "merged, but its worktree is kept: it holds work the merge did not take".into()
    }

    pub(crate) fn archived_worktree_kept() -> String {
        "archived, but its worktree is kept: it holds uncommitted work, or git could not say that \
         it holds none"
            .into()
    }

    pub(crate) fn rework_cap() -> String {
        "sent back a third time: nothing starts until someone looks at it and relaunches it".into()
    }

    pub(crate) fn awaiting_validation(approver: &str) -> String {
        format!("approved by {approver}: yours to validate")
    }

    pub(crate) fn merge_returned(cause: Option<EndCause>) -> String {
        match cause {
            Some(cause) => format!("the merge queue sent it back because {}", phrase(cause)),
            None => "the merge queue sent it back".into(),
        }
    }

    pub(crate) fn merge_stuck(cause: EndCause) -> String {
        format!("its merge failed twice ({}): fix the cause, then relaunch it", phrase(cause))
    }

    pub(crate) fn request_asked(who: &str, request: Option<i64>, text: &str) -> String {
        let quote = quote(text);
        let request = request.map(|id| format!(" (request {id})")).unwrap_or_default();
        format!("{who} asks the user{request}: {quote}")
    }

    pub(crate) fn request_answered(request: Option<i64>) -> String {
        match request {
            Some(id) => format!("the user answered request {id}"),
            None => "the user answered a request".into(),
        }
    }

    pub(crate) fn mentioned(who: &str) -> String {
        format!("{who} names you in a comment")
    }

    /// The reminder that rides on a digest: an answer still to apply (plan §9.3).
    pub(crate) fn unapplied(request: i64, card: i64) -> String {
        format!(
            "request {request} (card {card}) was answered and is not applied yet: \
             `wzdr request applied {request} -m \"<what was done>\"`"
        )
    }

    pub(crate) fn proposal(who: &str) -> String {
        format!("proposed by {who}: accept or dismiss it")
    }

    pub(crate) fn harness_suspended(
        harness: Option<&str>,
        cause: EndCause,
        next_trial_at: Option<Timestamp>,
    ) -> String {
        let harness = match harness {
            Some(id) => format!("the harness `{id}`"),
            None => "a harness".into(),
        };
        let next =
            next_trial_at.map(|at| format!(", next trial at {}", instant(at))).unwrap_or_default();
        format!("{harness} is suspended because {}{next}", phrase(cause))
    }

    pub(crate) fn run_unsandboxed(run: Option<RunId>, role: Option<&str>) -> String {
        let run = run.map(|id| format!(" {id}")).unwrap_or_default();
        let role = role.map(|name| format!(" of `{name}`")).unwrap_or_default();
        format!("run{run}{role} started without a sandbox")
    }

    pub(crate) fn skill_kept(skills: &[&str]) -> String {
        let names = match skills.is_empty() {
            true => String::new(),
            false => format!(": {}", skills.join(", ")),
        };
        format!("the upgrade kept the skills you edited{names}")
    }

    pub(crate) fn digest_line(card: Option<i64>, text: &str) -> String {
        match card {
            Some(id) => format!("- card {id}: {text}"),
            None => format!("- {text}"),
        }
    }

    pub(crate) const KEEP_WAITING: &str =
        "Keep `wzdr wait` running in the background to be told what comes next.";
}
