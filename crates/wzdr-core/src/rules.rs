//! Who may do what, and when (plan §7). Every function is pure: a fact the database does not hold is
//! an argument. A refusal is decided on the actor first (403), then on the card's state (409), then on
//! the request's content (400), except where a function says otherwise.

use crate::error::Error;
use crate::letters::plain_letters;
use crate::model::{
    Actor, Card, CardId, CardPatch, CrossHarness, Duty, FieldKind, FieldValue, Network, NewCard,
    NewFreeze, NewGesture, NewRequest, NewSpec, Note, Project, ProjectId, ProjectPatch,
    ProjectStatus, Proposal, Repository, Request, RequestAnswer, RequestKind, ReviewState, Role,
    RunKind, Settings, Status, Verdict,
};
use crate::ports::HarnessInfo;

/// « changes » verdicts after which the author is still launched again.
pub const MAX_REWORK: u32 = 2;
pub const MAX_COMMENT: usize = 20_000;
pub const MAX_DESCRIPTION: usize = 50_000;
pub const MAX_REASON: usize = 300;
/// A request's question: a title, and the reason of its freeze.
pub const MAX_QUESTION: usize = 300;
/// An option's label, which is a button.
pub const MAX_LABEL: usize = 120;
/// One item of a list of a form.
pub const MAX_ITEM: usize = 500;
/// Items of a list of a form, and fields of a form.
pub const MAX_LIST: usize = 12;
/// Links of a form.
pub const MAX_FORM_LINKS: usize = 8;
/// A project's description: one line, shown on its lane.
pub const MAX_SUMMARY: usize = 200;
/// Projects one project builds on.
pub const MAX_LINKS: usize = 16;
/// Repositories more of one project.
pub const MAX_REPOS: usize = 16;
/// A repository's name, which is typed after `--repo`.
pub const MAX_REPO_NAME: usize = 40;
/// A project's specification, in characters.
pub const MAX_SPEC: usize = 200_000;
/// A note of the user's notepad.
pub const MAX_NOTE: usize = 2_000;
/// The word for « none of these »: reserved, no option may have this id.
pub const NONE_OF_THESE: &str = "none";

const MAX_ROLE_NAME: usize = 32;
const DECISION_OPTIONS: std::ops::RangeInclusive<usize> = 2..=5;
const CHOICE_OPTIONS: std::ops::RangeInclusive<usize> = 2..=8;
const MAX_ID: usize = 32;
/// The assignees and reviewers that are not roles.
const PEOPLE: [&str; 2] = ["user", "lead"];
const RESERVED_NAMES: [&str; 3] = ["user", "lead", "system"];

/// What a move needs to know beyond the card.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveFacts {
    pub active_run: Option<RunKind>,
    pub open_sub_cards: Vec<CardId>,
    /// The tip of the card's branch.
    pub tip: Option<String>,
    pub settings: Settings,
    /// The harness of the card's last work run.
    pub author_harness: Option<String>,
}

/// What a move does besides changing the column.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveEffect {
    pub validates: bool,
    pub reopens: bool,
    pub delegated: bool,
    /// The card asks for a run again.
    pub new_entry: bool,
    pub thaws: bool,
    pub warning: Option<String>,
}

fn forbidden(sentence: impl Into<String>) -> Error {
    Error::Forbidden(sentence.into())
}

fn conflict(sentence: impl Into<String>) -> Error {
    Error::Conflict(sentence.into())
}

fn invalid(sentence: impl Into<String>) -> Error {
    Error::Invalid(sentence.into())
}

/// The user and the lead; `what` completes « only the user or the lead may … ».
fn user_or_lead(actor: &Actor, what: &str) -> Result<(), Error> {
    match actor {
        Actor::Human | Actor::Lead => Ok(()),
        _ => Err(forbidden(format!("only the user or the lead may {what}"))),
    }
}

/// The user, the lead, or the agent whose card it is.
fn on_own_card(actor: &Actor, card: &Card, what: &str) -> Result<(), Error> {
    match actor {
        Actor::Human | Actor::Lead => Ok(()),
        Actor::Agent { card: own, .. } if *own == card.id => Ok(()),
        _ => Err(forbidden(format!(
            "an agent may {what} on its own card only: ask the user or the lead for card {}",
            card.id
        ))),
    }
}

fn not_archived(card: &Card) -> Result<(), Error> {
    match card.archived_at {
        Some(_) => {
            Err(conflict(format!("card {} is archived: nothing on it changes any more", card.id)))
        }
        None => Ok(()),
    }
}

/// Whether `name`, an assignee or a reviewer, is the actor.
fn is_actor(actor: &Actor, name: Option<&str>) -> bool {
    let own = match actor {
        Actor::Human => "user",
        Actor::Lead => "lead",
        Actor::System => "system",
        Actor::Agent { role, .. } => role,
    };
    name == Some(own)
}

fn check_length(what: &str, text: &str, max: usize) -> Result<(), Error> {
    if text.chars().count() > max {
        return Err(invalid(format!("{what} holds at most {max} characters: shorten it")));
    }
    Ok(())
}

/// `None` and `""` name nobody.
fn named(value: Option<&str>) -> Option<&str> {
    value.filter(|name| !name.is_empty())
}

fn check_holder(name: &str, duty: Duty, roles: &[Role]) -> Result<(), Error> {
    if PEOPLE.contains(&name) || roles.iter().any(|r| r.name == name && r.active && r.duty == duty)
    {
        return Ok(());
    }
    let (what, kind) = match duty {
        Duty::Work => ("an assignee", "work"),
        Duty::Review => ("a reviewer", "review"),
    };
    Err(invalid(format!("`{name}` cannot be {what}: give `user`, `lead` or an active {kind} role")))
}

fn check_distinct(assignee: Option<&str>, reviewer: Option<&str>) -> Result<(), Error> {
    match (assignee, reviewer) {
        (Some(a), Some(r)) if a == r => {
            Err(invalid(format!("`{a}` cannot review its own work: name another reviewer")))
        }
        _ => Ok(()),
    }
}

/// The parent's project is compared by the caller: a new card names its project by its slug.
pub fn check_create(
    actor: &Actor,
    new: &NewCard,
    parent: Option<&Card>,
    roles: &[Role],
) -> Result<(), Error> {
    let proposes = new.proposal && matches!(new.status, None | Some(Status::Backlog));
    match actor {
        Actor::Human | Actor::Lead => {}
        Actor::Agent { .. } if proposes => {}
        Actor::Agent { .. } => {
            return Err(forbidden(
                "an agent only proposes cards: create a proposal, which goes to the backlog",
            ));
        }
        Actor::System => return Err(forbidden("only the user, the lead or an agent create cards")),
    }
    if new.status == Some(Status::Done) {
        return Err(forbidden(
            "a card is not created `done`: create it elsewhere, then validate it",
        ));
    }
    if let Some(id) = new.parent_id
        && parent.is_none()
    {
        return Err(Error::NotFound(format!("there is no card {id}: name an existing parent")));
    }
    check_length("a description", &new.description, MAX_DESCRIPTION)?;
    let assignee = named(new.assignee.as_deref());
    let reviewer = named(new.reviewer.as_deref());
    if let Some(name) = assignee {
        check_holder(name, Duty::Work, roles)?;
    }
    if let Some(name) = reviewer {
        check_holder(name, Duty::Review, roles)?;
    }
    check_distinct(assignee, reviewer)
}

/// Only the direct parent is known here: the caller looks for a longer cycle.
pub fn check_edit(
    actor: &Actor,
    card: &Card,
    patch: &CardPatch,
    parent: Option<&Card>,
    roles: &[Role],
) -> Result<(), Error> {
    user_or_lead(actor, "edit a card")?;
    not_archived(card)?;
    if let Some(description) = &patch.description {
        check_length("a description", description, MAX_DESCRIPTION)?;
    }
    if let Some(name) = named(patch.assignee.as_deref()) {
        check_holder(name, Duty::Work, roles)?;
    }
    if let Some(name) = named(patch.reviewer.as_deref()) {
        check_holder(name, Duty::Review, roles)?;
    }
    if patch.assignee.is_some() || patch.reviewer.is_some() {
        check_distinct(
            named(patch.assignee.as_deref().or(card.assignee.as_deref())),
            named(patch.reviewer.as_deref().or(card.reviewer.as_deref())),
        )?;
    }
    if let Some(id) = patch.parent_id.filter(|id| *id != 0) {
        let Some(parent) = parent else {
            return Err(Error::NotFound(format!("there is no card {id}: name an existing parent")));
        };
        if parent.project_id != card.project_id {
            return Err(invalid(format!(
                "card {} is in another project: name a parent of this card's project",
                parent.id
            )));
        }
        if parent.id == card.id || parent.parent_id == Some(card.id) {
            return Err(invalid(format!(
                "card {} cannot be the parent of card {}: that makes a cycle",
                parent.id, card.id
            )));
        }
    }
    Ok(())
}

/// How many files of a worktree a refusal names.
const FILES_NAMED: usize = 20;

/// An agent hands its card over with nothing uncommitted: `files` are the lines of `git status`. The
/// merge would return the card otherwise, after a review and a validation were spent on it.
pub fn check_handover(id: CardId, files: &[String]) -> Result<(), Error> {
    if files.is_empty() {
        return Ok(());
    }
    let mut named: Vec<&str> = files.iter().take(FILES_NAMED).map(String::as_str).collect();
    let rest = format!("(+{})", files.len().saturating_sub(FILES_NAMED));
    if files.len() > FILES_NAMED {
        named.push(&rest);
    }
    let named = named.join("\n");
    Err(conflict(format!(
        "card {id} is not handed over, its worktree holds uncommitted changes:\n{named}\nCommit what \
         belongs to the card, delete what does not (caches, build outputs), or add it to \
         `.gitignore` and commit that; then run `wzdr card move {id} review` again"
    )))
}

/// A move to the card's own column only changes its position.
pub fn check_move(
    actor: &Actor,
    card: &Card,
    to: Status,
    facts: &MoveFacts,
) -> Result<MoveEffect, Error> {
    let from = card.status;
    let validates = to == Status::Done && from != Status::Done;
    let reopens = from == Status::Done && to != Status::Done;
    match actor {
        Actor::Human => {}
        Actor::Lead if reopens => {
            return Err(forbidden("only the user reopens a card that is `done`"));
        }
        Actor::Lead => {}
        Actor::Agent { card: own, kind: RunKind::Work, .. }
            if *own == card.id && from == Status::InProgress && to == Status::Review => {}
        _ => {
            return Err(forbidden(
                "an agent only moves its own card from `in_progress` to `review`, from a work run",
            ));
        }
    }
    not_archived(card)?;
    if validates {
        if *actor == Actor::Lead {
            check_delegation(card, facts)?;
        }
        if !facts.open_sub_cards.is_empty() {
            let open: Vec<String> = facts.open_sub_cards.iter().map(ToString::to_string).collect();
            return Err(conflict(format!(
                "card {} has open sub-cards ({}): close or archive them first",
                card.id,
                open.join(", ")
            )));
        }
    }
    let warning = facts.active_run.filter(|_| validates).map(|kind| {
        let kind = match kind {
            RunKind::Work => "work",
            RunKind::Review => "review",
            RunKind::Merge => "merge",
        };
        format!("a {kind} run is still active on card {}: it is told, then stopped", card.id)
    });
    Ok(MoveEffect {
        validates,
        reopens,
        delegated: validates && *actor == Actor::Lead,
        new_entry: from != to && matches!(to, Status::Todo | Status::Review | Status::Done),
        thaws: validates && card.frozen.is_some(),
        warning,
    })
}

/// The conditions of a validation by delegation (plan §7.4), save the sub-cards, which hold for
/// everybody: the four `lead_may_validate` decides, then the three of the moment.
fn check_delegation(card: &Card, facts: &MoveFacts) -> Result<(), Error> {
    let id = card.id;
    lead_may_validate(card, facts.author_harness.as_deref(), &facts.settings)?;
    if card.frozen.is_some() {
        return Err(conflict(format!("card {id} is frozen: thaw it first")));
    }
    if facts.active_run.is_some() {
        return Err(conflict(format!("a run is active on card {id}: wait for its end or stop it")));
    }
    if card.approved_sha != facts.tip {
        return Err(conflict(format!(
            "the branch of card {id} moved since its approval: it needs its review again"
        )));
    }
    Ok(())
}

/// Whether the lead may validate this card in the user's place, as the card and the settings are
/// (plan §10.1): the first four conditions of the delegation, in their order. Says nothing of the
/// moment (frozen, a run, the branch's tip). What the lead may not do comes first (403), what is not
/// ready after (409).
pub fn lead_may_validate(
    card: &Card,
    author_harness: Option<&str>,
    settings: &Settings,
) -> Result<(), Error> {
    let id = card.id;
    if !settings.delegation {
        return Err(forbidden("delegation is off: the user validates"));
    }
    if card.assignee.as_deref() == Some("lead") || card.reviewed_by.as_deref() == Some("lead") {
        return Err(forbidden(format!(
            "the lead worked on or approved card {id}: the user validates it"
        )));
    }
    if card.status != Status::Review || card.review_state != Some(ReviewState::Approved) {
        return Err(conflict(format!("card {id} is not approved in `review`: have it reviewed")));
    }
    // An agent's verdict carries its harness; the user's and the lead's carry none.
    let independent_approval = card.reviewed_by.as_deref() == Some("user")
        || card.reviewed_harness.as_deref().is_some_and(|harness| {
            independent(Some(harness), author_harness, settings.cross_harness)
        });
    if !independent_approval {
        return Err(forbidden(format!(
            "the approval of card {id} is not independent: the user validates it, or a review role \
             of another harness reviews it again"
        )));
    }
    Ok(())
}

/// Writing a note: the user or the lead, not empty, `MAX_NOTE` characters.
pub fn check_note(actor: &Actor, text: &str) -> Result<(), Error> {
    check_notes(actor)?;
    if text.trim().is_empty() {
        return Err(invalid("a note is not empty: write something"));
    }
    check_length("a note", text, MAX_NOTE)
}

/// Reading, promoting and discarding notes: the user or the lead.
pub fn check_notes(actor: &Actor) -> Result<(), Error> {
    user_or_lead(actor, "use the notepad")
}

/// A note that became a card or was discarded is closed for good.
pub fn check_note_open(note: &Note) -> Result<(), Error> {
    if note.closed_at.is_some() {
        return Err(conflict(format!(
            "note {} is closed: it became a card or was discarded",
            note.id
        )));
    }
    Ok(())
}

/// Reading mentions: the user alone.
pub fn check_read_mentions(actor: &Actor) -> Result<(), Error> {
    if *actor != Actor::Human {
        return Err(forbidden("only the user reads the mentions"));
    }
    Ok(())
}

/// Assign the card to oneself and put it in progress.
pub fn check_take(actor: &Actor, card: &Card) -> Result<(), Error> {
    user_or_lead(actor, "take a card")?;
    not_archived(card)?;
    if card.status == Status::Done {
        return Err(conflict(format!("card {} is `done`: reopen it first", card.id)));
    }
    check_distinct(Some(&actor.label()), card.reviewer.as_deref())
}

pub fn check_comment(actor: &Actor, card: &Card, body: &str) -> Result<(), Error> {
    on_own_card(actor, card, "comment")?;
    not_archived(card)?;
    if body.trim().is_empty() {
        return Err(invalid("a comment is not empty: write something"));
    }
    check_length("a comment", body, MAX_COMMENT)
}

/// `author_harness` is the harness of the card's last work run.
pub fn check_review(
    actor: &Actor,
    card: &Card,
    verdict: Verdict,
    comment: Option<&str>,
    author_harness: Option<&str>,
    settings: &Settings,
) -> Result<(), Error> {
    let harness = match actor {
        Actor::Human | Actor::Lead => None,
        Actor::Agent { card: own, kind: RunKind::Review, harness, .. } if *own == card.id => {
            Some(harness.as_str())
        }
        _ => {
            return Err(forbidden(
                "an agent only gives a verdict from a review run, on that run's card",
            ));
        }
    };
    if is_actor(actor, card.assignee.as_deref()) {
        return Err(forbidden("nobody reviews their own work: leave the verdict to somebody else"));
    }
    if !independent(harness, author_harness, settings.cross_harness) {
        return Err(forbidden(
            "the setting `review.cross_harness` is `require`: a review role of another harness \
             reviews this card",
        ));
    }
    not_archived(card)?;
    if card.status != Status::Review {
        return Err(conflict(format!("card {} is not in `review`: move it there first", card.id)));
    }
    if card.review_state == Some(ReviewState::Approved) {
        return Err(conflict(format!(
            "card {} is already approved: it is reviewed again when it enters `review` again",
            card.id
        )));
    }
    let comment = comment.unwrap_or_default();
    if verdict == Verdict::Changes && comment.trim().is_empty() {
        return Err(invalid("`changes` needs a comment: say what to change"));
    }
    check_length("a comment", comment, MAX_COMMENT)
}

/// `already_met`: what the card would wait for has happened.
pub fn check_freeze(
    actor: &Actor,
    card: &Card,
    freeze: &NewFreeze,
    already_met: bool,
) -> Result<(), Error> {
    on_own_card(actor, card, "freeze")?;
    not_archived(card)?;
    if freeze.reason.trim().is_empty() {
        return Err(invalid("a freeze needs a reason: say what the card waits for"));
    }
    check_length("a freeze reason", &freeze.reason, MAX_REASON)?;
    if already_met {
        return Err(conflict("what this freeze waits for has already happened: do not freeze"));
    }
    Ok(())
}

pub fn check_unfreeze(actor: &Actor, card: &Card) -> Result<(), Error> {
    on_own_card(actor, card, "thaw")?;
    not_archived(card)?;
    if card.frozen.is_none() {
        return Err(conflict(format!("card {} is not frozen: there is nothing to thaw", card.id)));
    }
    Ok(())
}

pub fn check_relaunch(actor: &Actor, card: &Card, active_run: bool) -> Result<(), Error> {
    user_or_lead(actor, "relaunch a card")?;
    not_archived(card)?;
    if active_run {
        return Err(conflict(format!("a run is active on card {}: stop it first", card.id)));
    }
    Ok(())
}

pub fn check_archive(
    actor: &Actor,
    card: &Card,
    open_sub_cards: bool,
    active_run: bool,
) -> Result<(), Error> {
    user_or_lead(actor, "archive a card")?;
    if *actor == Actor::Lead && card.status == Status::Done {
        return Err(forbidden("only the user archives a card that is `done`"));
    }
    not_archived(card)?;
    if open_sub_cards {
        return Err(conflict(format!(
            "card {} has open sub-cards: close or archive them first",
            card.id
        )));
    }
    if active_run {
        return Err(conflict(format!("a run is active on card {}: stop it first", card.id)));
    }
    Ok(())
}

/// Accept or dismiss a proposal.
pub fn check_triage(actor: &Actor, card: &Card) -> Result<(), Error> {
    user_or_lead(actor, "accept or dismiss a proposal")?;
    not_archived(card)?;
    if card.proposal != Some(Proposal::Open) {
        return Err(conflict(format!("card {} is not an open proposal", card.id)));
    }
    Ok(())
}

/// The words an answer to a request of this kind may choose from, besides the options of a decision:
/// a trial's and a validation's verdicts. A decision has none: its choices are its options.
pub fn verdicts(kind: RequestKind) -> &'static [&'static str] {
    match kind {
        RequestKind::Trial => &["passed", "failed"],
        RequestKind::Validation => &["approved", "changes"],
        RequestKind::Decision => &[],
    }
}

/// An id: letters, digits and `_`, starting with a lowercase letter, at most 32 characters.
fn is_id(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && text.len() <= MAX_ID
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn one_line(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && !text.contains('\n') && text.chars().count() <= max
}

/// A list of at most `MAX_LIST` items of at most `MAX_ITEM` characters, none empty.
fn list_problems(problems: &mut Vec<String>, place: &str, items: &[String]) {
    if items.len() > MAX_LIST {
        problems.push(format!("{place}: at most {MAX_LIST} items, this one has {}", items.len()));
    }
    for (i, item) in items.iter().enumerate() {
        if item.trim().is_empty() {
            problems.push(format!("{place}[{i}]: an item is not empty, write it or remove it"));
        } else if item.chars().count() > MAX_ITEM {
            problems.push(format!("{place}[{i}]: at most {MAX_ITEM} characters"));
        }
    }
}

fn id_problem(problems: &mut Vec<String>, place: &str, id: &str) {
    if !is_id(id) {
        problems.push(format!(
            "{place}: `{id}` is not an id, write letters, digits and `_`, starting with a letter \
             (at most {MAX_ID} characters)"
        ));
    }
}

/// Every problem of a request's question and form, in the order of plan §7.3. Empty: it is well formed.
pub fn form_problems(new: &NewRequest) -> Vec<String> {
    let form = &new.form;
    let mut problems = Vec::new();
    // 1. The question.
    if !one_line(&new.text, MAX_QUESTION) {
        problems.push(format!("text: the question is one line of 1 to {MAX_QUESTION} characters"));
    }
    // 2. The options, the recommendation, the reason.
    if new.kind == RequestKind::Decision {
        if !DECISION_OPTIONS.contains(&form.options.len()) {
            problems.push(format!(
                "options: a decision offers {} to {} options, this one has {}",
                DECISION_OPTIONS.start(),
                DECISION_OPTIONS.end(),
                form.options.len()
            ));
        }
        let recommended = form.options.iter().filter(|o| o.recommended).count();
        if recommended != 1 {
            problems.push(format!(
                "recommended: a decision recommends exactly one option, this one recommends \
                 {recommended}"
            ));
        }
        if form.why.trim().is_empty() {
            problems.push("why: a decision says why it recommends its option".to_owned());
        }
    } else if !form.options.is_empty() {
        problems.push(format!(
            "options: a {} has no options, this one has {}",
            if new.kind == RequestKind::Trial { "trial" } else { "validation" },
            form.options.len()
        ));
    }
    // 3. What each option is.
    for (i, option) in form.options.iter().enumerate() {
        if option.id == NONE_OF_THESE {
            problems.push(format!(
                "options[{i}].id: `{NONE_OF_THESE}` is the board's word for « none of these », \
                 choose another id"
            ));
        } else {
            id_problem(&mut problems, &format!("options[{i}].id"), &option.id);
            if form.options[..i].iter().any(|other| other.id == option.id) {
                problems
                    .push(format!("options[{i}].id: `{}` is already an option's id", option.id));
            }
        }
        if !one_line(&option.label, MAX_LABEL) {
            problems.push(format!("options[{i}].label: one line of 1 to {MAX_LABEL} characters"));
        } else if form.options[..i].iter().any(|other| other.label == option.label) {
            problems.push(format!(
                "options[{i}].label: `{}` is already an option's label",
                option.label
            ));
        }
        if option.implies.contains('\n') || option.implies.chars().count() > MAX_REASON {
            problems
                .push(format!("options[{i}].implies: one line of at most {MAX_REASON} characters"));
        }
    }
    // 4. A trial's steps.
    if new.kind == RequestKind::Trial && form.steps.is_empty() {
        problems.push("steps: a trial has at least one step".to_owned());
    }
    // 5. The lists.
    list_problems(&mut problems, "steps", &form.steps);
    list_problems(&mut problems, "criteria", &form.criteria);
    for (i, option) in form.options.iter().enumerate() {
        list_problems(&mut problems, &format!("options[{i}].pros"), &option.pros);
        list_problems(&mut problems, &format!("options[{i}].cons"), &option.cons);
    }
    // 6. The fields.
    if form.fields.len() > MAX_LIST {
        problems.push(format!(
            "fields: at most {MAX_LIST} fields, this one has {}: a longer form is a document, \
             delivered",
            form.fields.len()
        ));
    }
    for (i, field) in form.fields.iter().enumerate() {
        id_problem(&mut problems, &format!("fields[{i}].id"), &field.id);
        if form.fields[..i].iter().any(|other| other.id == field.id) {
            problems.push(format!("fields[{i}].id: `{}` is already a field's id", field.id));
        }
        if field.label.trim().is_empty() {
            problems.push(format!("fields[{i}].label: a field has a label"));
        }
        if let FieldKind::Choice { options } = &field.kind {
            let mut distinct = options.clone();
            distinct.sort_unstable();
            distinct.dedup();
            if !CHOICE_OPTIONS.contains(&distinct.len())
                || distinct.len() != options.len()
                || options.iter().any(|o| !one_line(o, MAX_LABEL))
            {
                problems.push(format!(
                    "fields[{i}].kind.options: a choice field has {} to {} distinct options, each \
                     one line",
                    CHOICE_OPTIONS.start(),
                    CHOICE_OPTIONS.end()
                ));
            }
        }
    }
    // 7. The links.
    if form.links.len() > MAX_FORM_LINKS {
        problems.push(format!(
            "links: at most {MAX_FORM_LINKS} links, this one has {}",
            form.links.len()
        ));
    }
    for (i, link) in form.links.iter().enumerate() {
        if !(link.url.starts_with("http://") || link.url.starts_with("https://")) {
            problems
                .push(format!("links[{i}].url: `{}` starts with http:// or https://", link.url));
        }
        if link.text.trim().is_empty() {
            problems.push(format!("links[{i}].text: a link has a text"));
        }
    }
    // 8. The context.
    if form.context.chars().count() > MAX_COMMENT {
        problems.push(format!("context: at most {MAX_COMMENT} characters"));
    }
    if form.why.chars().count() > MAX_COMMENT {
        problems.push(format!("why: at most {MAX_COMMENT} characters"));
    }
    problems
}

pub fn check_ask(actor: &Actor, card: &Card, new: &NewRequest) -> Result<(), Error> {
    on_own_card(actor, card, "ask a request")?;
    not_archived(card)?;
    if new.text.trim().is_empty() {
        return Err(invalid("a request needs a text: say what you ask"));
    }
    let problems = form_problems(new);
    if problems.is_empty() {
        return Ok(());
    }
    Err(invalid(format!(
        "the form is refused ({} problem{}): {}",
        problems.len(),
        if problems.len() == 1 { "" } else { "s" },
        problems.join("; ")
    )))
}

fn still_open(request: &Request) -> Result<(), Error> {
    if request.answered_at.is_some() || request.withdrawn_at.is_some() {
        return Err(conflict(format!("request {} is closed: ask a new one", request.id)));
    }
    Ok(())
}

fn ticks(words: &[String]) -> String {
    words.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", ")
}

pub fn check_answer(actor: &Actor, request: &Request, answer: &RequestAnswer) -> Result<(), Error> {
    if *actor != Actor::Human {
        return Err(forbidden("only the user answers a request"));
    }
    still_open(request)?;
    let id = request.id;
    let text = answer.text.as_deref().unwrap_or_default();
    // The choice. A decision of I1 that kept no option takes any choice, null included.
    let mut allowed: Vec<String> = request.form.options.iter().map(|o| o.id.clone()).collect();
    if request.kind == RequestKind::Decision {
        allowed.push(NONE_OF_THESE.to_owned());
    } else {
        allowed.extend(verdicts(request.kind).iter().map(|v| (*v).to_owned()));
    }
    let free = request.kind == RequestKind::Decision && request.form.options.is_empty();
    if !free {
        match answer.choice.as_deref() {
            None => {
                return Err(invalid(format!(
                    "request {id} needs a `choice`: give one of {}",
                    ticks(&allowed)
                )));
            }
            Some(choice) if !allowed.iter().any(|a| a == choice) => {
                return Err(invalid(format!(
                    "`{choice}` is not a choice of request {id}: give one of {}",
                    ticks(&allowed)
                )));
            }
            Some(_) => {}
        }
    }
    let choice = answer.choice.as_deref();
    if let Some(choice @ ("none" | "failed" | "changes")) = choice
        && text.trim().is_empty()
    {
        return Err(invalid(format!(
            "the choice `{choice}` needs a `text`: say what you want instead, what you saw or what \
             to change"
        )));
    }
    for (key, value) in &answer.values {
        let Some(field) = request.form.fields.iter().find(|f| f.id == *key) else {
            return Err(invalid(format!(
                "`{key}` is not a field of request {id}: answer the fields it has"
            )));
        };
        let fits = match (&field.kind, value) {
            (FieldKind::Text | FieldKind::Long, FieldValue::Text(_))
            | (FieldKind::Number { .. }, FieldValue::Number(_))
            | (FieldKind::Check, FieldValue::Check(_)) => None,
            (FieldKind::Choice { options }, FieldValue::Text(t)) if options.contains(t) => None,
            (FieldKind::Text | FieldKind::Long, _) => Some("a text".to_owned()),
            (FieldKind::Number { .. }, _) => Some("a number".to_owned()),
            (FieldKind::Check, _) => Some("true or false".to_owned()),
            (FieldKind::Choice { options }, _) => Some(format!("one of {}", ticks(options))),
        };
        if let Some(what) = fits {
            return Err(invalid(format!("the field `{key}` takes {what}")));
        }
    }
    if choice != Some(NONE_OF_THESE)
        && let Some(field) =
            request.form.fields.iter().find(|f| f.required && !answer.values.contains_key(&f.id))
    {
        return Err(invalid(format!(
            "the field `{}` is required: give it a value, or choose `{NONE_OF_THESE}`",
            field.id
        )));
    }
    check_length("an answer", text, MAX_COMMENT)
}

/// Who says what was done with an answer: the user, the lead, the agent of the request's card.
pub fn check_applied(actor: &Actor, request: &Request) -> Result<(), Error> {
    match actor {
        Actor::Human | Actor::Lead => {}
        Actor::Agent { card, .. } if *card == request.card_id => {}
        _ => {
            return Err(forbidden(
                "only the user, the lead or an agent of the request's card marks an answer applied",
            ));
        }
    }
    if request.withdrawn_at.is_some() {
        return Err(conflict(format!("request {} was withdrawn: nothing to apply", request.id)));
    }
    if request.answered_at.is_none() {
        return Err(conflict(format!(
            "request {} is not answered yet: nothing to apply",
            request.id
        )));
    }
    if request.applied_at.is_some() {
        return Err(conflict(format!("request {} is already applied", request.id)));
    }
    Ok(())
}

/// A gesture is a card an agent may create from its own card: the one exception to `check_create`.
pub fn check_gesture(actor: &Actor, card: &Card, new: &NewGesture) -> Result<(), Error> {
    on_own_card(actor, card, "ask a gesture")?;
    not_archived(card)?;
    if new.title.trim().is_empty() {
        return Err(invalid("a gesture needs a title: say what the user does"));
    }
    check_length("the title of a gesture", &new.title, MAX_QUESTION)?;
    if new.description.trim().is_empty() {
        return Err(invalid(
            "a gesture needs a description: say why, the exact commands and how to undo",
        ));
    }
    check_length("a description", &new.description, MAX_DESCRIPTION)
}

/// An agent withdraws what its own run asked: an instance's label is used again by later runs.
pub fn check_withdraw(actor: &Actor, request: &Request) -> Result<(), Error> {
    match actor {
        Actor::Human | Actor::Lead => {}
        Actor::Agent { run, .. } if request.run_id == Some(*run) => {}
        _ => return Err(forbidden("an agent only withdraws the request its run asked")),
    }
    still_open(request)
}

/// Deliver a file for a card.
pub fn check_deliver(actor: &Actor, card: &Card) -> Result<(), Error> {
    on_own_card(actor, card, "deliver")?;
    not_archived(card)
}

/// Roles, settings, projects and lifting a suspension.
pub fn check_admin(actor: &Actor) -> Result<(), Error> {
    match actor {
        Actor::Human => Ok(()),
        _ => Err(forbidden("only the user changes the board's configuration")),
    }
}

/// An archived project takes no new card.
pub fn project_open(project: &Project) -> Result<(), Error> {
    match project.archived_at {
        Some(_) => Err(conflict(format!(
            "project `{}` is archived: bring it back with `wzdr project unarchive {}`",
            project.slug, project.slug
        ))),
        None => Ok(()),
    }
}

/// The user changes anything of a project; the lead its description and its status between `scoping`
/// and `active`.
pub fn check_project_patch(
    actor: &Actor,
    project: &Project,
    patch: &ProjectPatch,
) -> Result<(), Error> {
    let status_moves = patch.status.is_some_and(|to| to != project.status);
    let leaves_or_enters_done = status_moves
        && (patch.status == Some(ProjectStatus::Done) || project.status == ProjectStatus::Done);
    match actor {
        Actor::Human => {}
        Actor::Lead => {
            if patch.name.is_some() || patch.main_branch.is_some() || patch.verify_cmd.is_some() {
                return Err(forbidden(
                    "only the user changes a project's name, branch or check command",
                ));
            }
            if leaves_or_enters_done {
                return Err(forbidden("only the user moves a project to `done`, or out of it"));
            }
        }
        _ => {
            return Err(forbidden("only the user or the lead may change a project"));
        }
    }
    if patch.merge_mode.is_some() && *actor != Actor::Human {
        return Err(forbidden("only the user changes how a project's cards are merged"));
    }
    project_open(project)?;
    if let Some(text) = &patch.description {
        if text.contains(['\n', '\r']) {
            return Err(invalid("a project's description is one line: remove the line breaks"));
        }
        check_length("a project's description", text, MAX_SUMMARY)?;
    }
    Ok(())
}

/// A project's mode does not change under a card that waits for its pull request: `waiting` of them
/// do. Judged after [`check_project_patch`].
pub fn check_merge_switch(
    project: &Project,
    patch: &ProjectPatch,
    waiting: u32,
) -> Result<(), Error> {
    let switches = patch.merge_mode.is_some_and(|to| to != project.merge_mode);
    if switches && waiting > 0 {
        return Err(conflict(format!(
            "project `{}` has {waiting} card(s) waiting for a pull request: merge or close them \
             first",
            project.slug
        )));
    }
    Ok(())
}

/// Archive a project: the user alone, and only when no card of it is open.
pub fn check_project_archive(
    actor: &Actor,
    project: &Project,
    open_cards: u32,
) -> Result<(), Error> {
    check_admin(actor)?;
    project_open(project)?;
    if open_cards > 0 {
        return Err(conflict(format!(
            "project `{}` still has {open_cards} open card(s): archive them or finish them first",
            project.slug
        )));
    }
    Ok(())
}

/// Bring an archived project back.
pub fn check_project_unarchive(actor: &Actor, project: &Project) -> Result<(), Error> {
    check_admin(actor)?;
    match project.archived_at {
        Some(_) => Ok(()),
        None => Err(conflict(format!("project `{}` is not archived", project.slug))),
    }
}

/// `from` builds on `to`. `edges` are the links that exist, `(from, to)` by id.
pub fn check_link(
    actor: &Actor,
    from: &Project,
    to: &Project,
    edges: &[(ProjectId, ProjectId)],
) -> Result<(), Error> {
    user_or_lead(actor, "link projects")?;
    if from.archived_at.is_some() || to.archived_at.is_some() {
        let which = if from.archived_at.is_some() { from } else { to };
        return Err(conflict(format!(
            "project `{}` is archived: bring it back before linking it",
            which.slug
        )));
    }
    if from.id == to.id {
        return Err(invalid("a project cannot build on itself"));
    }
    if edges.contains(&(from.id, to.id)) {
        return Err(conflict(format!("project `{}` already builds on `{}`", from.slug, to.slug)));
    }
    // A cycle: `to` already builds on `from`, directly or through others.
    let mut seen = vec![to.id];
    let mut next = vec![to.id];
    while let Some(at) = next.pop() {
        for (_, step) in edges.iter().filter(|(source, _)| *source == at) {
            if *step == from.id {
                return Err(invalid(format!(
                    "project `{}` already builds on `{}`, directly or through others: \
                     a link would make a cycle",
                    to.slug, from.slug
                )));
            }
            if !seen.contains(step) {
                seen.push(*step);
                next.push(*step);
            }
        }
    }
    if edges.iter().filter(|(source, _)| *source == from.id).count() >= MAX_LINKS {
        return Err(invalid(format!(
            "a project builds on at most {MAX_LINKS} projects: unlink one first"
        )));
    }
    Ok(())
}

/// Remove a link.
pub fn check_unlink(actor: &Actor, _from: &Project) -> Result<(), Error> {
    user_or_lead(actor, "unlink projects")
}

/// Save a version of a project's specification: the user or the lead, on a project that is open,
/// from the version that is current (GC23), whole and within bounds.
pub fn check_spec(actor: &Actor, project: &Project, new: &NewSpec) -> Result<(), Error> {
    user_or_lead(actor, "save a specification")?;
    project_open(project)?;
    if new.base_version != project.spec_version {
        return Err(conflict(format!(
            "the specification changed since version {} (it is at version {}): read it again, \
             carry your edit over, save again",
            new.base_version, project.spec_version
        )));
    }
    check_length("a specification", new.text.trim_end(), MAX_SPEC)?;
    if new.note.contains(['\n', '\r']) {
        return Err(invalid("a version's note is one line: remove the line breaks"));
    }
    check_length("a version's note", &new.note, MAX_REASON)
}

/// Stop a run, or send it a message.
pub fn check_run_control(actor: &Actor) -> Result<(), Error> {
    user_or_lead(actor, "stop or message a run")
}

pub fn check_role(role: &Role, harnesses: &[HarnessInfo]) -> Result<(), Error> {
    let name = role.name.as_str();
    if RESERVED_NAMES.contains(&name) {
        return Err(invalid(format!("`{name}` is not a role's name: choose another one")));
    }
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.len() > MAX_ROLE_NAME || !name.chars().all(allowed) {
        return Err(invalid(format!(
            "a role's name is 1 to {MAX_ROLE_NAME} characters among a-z, 0-9 and `-`"
        )));
    }
    if role.max_instances == 0 {
        return Err(invalid("a role runs at least one instance: set `max_instances` to 1 or more"));
    }
    let Some(harness) = harnesses.iter().find(|h| h.id == role.harness) else {
        let known: Vec<&str> = harnesses.iter().map(|h| h.id.as_str()).collect();
        return Err(invalid(format!(
            "unknown harness `{}`: use one of {}",
            role.harness,
            known.join(", ")
        )));
    };
    if role.network == Network::None && harness.needs_network {
        return Err(invalid(format!(
            "the harness `{}` needs the network: set the role's network to `host`",
            harness.id
        )));
    }
    Ok(())
}

/// The rules checked again inside the claim's transaction (plan §8.5). `role` is `None` for a merge.
pub fn check_claim(card: &Card, kind: RunKind, role: Option<&Role>) -> Result<(), Error> {
    let id = card.id;
    not_archived(card)?;
    if card.frozen.is_some() {
        return Err(conflict(format!("card {id} is frozen: thaw it first")));
    }
    let (columns, duty): (&[Status], _) = match kind {
        RunKind::Work => (&[Status::Todo, Status::InProgress], Some(Duty::Work)),
        RunKind::Review => (&[Status::Review], Some(Duty::Review)),
        RunKind::Merge => (&[Status::Done], None),
    };
    if !columns.contains(&card.status) {
        return Err(conflict(format!("card {id} is not in the column of this kind of run")));
    }
    if kind == RunKind::Review && card.review_state == Some(ReviewState::Approved) {
        return Err(conflict(format!("card {id} is already approved")));
    }
    // A card with a pull request is the forge's.
    if kind == RunKind::Merge && (card.merged_at.is_some() || card.pull_request.is_some()) {
        return Err(conflict(format!("card {id} is already merged")));
    }
    match (duty, role) {
        (None, None) => Ok(()),
        (None, Some(role)) => Err(conflict(format!("a merge has no role, `{}` given", role.name))),
        (Some(_), None) => Err(conflict(format!("a run on card {id} needs a role"))),
        (Some(_), Some(role)) if !role.active => {
            Err(conflict(format!("the role `{}` is inactive: enable it", role.name)))
        }
        (Some(duty), Some(role)) if role.duty != duty => {
            Err(conflict(format!("the role `{}` does not do this kind of run", role.name)))
        }
        _ => Ok(()),
    }
}

/// Whether an approval counts as independent of the author. `approver_harness` is `None` for the user
/// and the lead.
pub fn independent(
    approver_harness: Option<&str>,
    author_harness: Option<&str>,
    rule: CrossHarness,
) -> bool {
    match (rule, approver_harness, author_harness) {
        (CrossHarness::Require, Some(approver), Some(author)) => approver != author,
        _ => true,
    }
}

/// A name as a project's slug: lower-case letters, digits and `-`, an accented Latin letter written
/// plain ([`plain_letters`]); `project` when nothing is left. The page writes the same one (`slugOf`).
pub fn project_slug(name: &str) -> String {
    let name = plain_letters(&name.to_lowercase());
    let words: Vec<&str> =
        name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "project".to_owned() } else { words.join("-") }
}

/// A folder's name as a repository's: lower-case, an accented Latin letter written plain, each run of
/// what is not a letter or a digit one `-`, none at either end, cut at `MAX_REPO_NAME`; `repo` when
/// nothing is left.
pub fn repo_name(path: &str) -> String {
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let mut name = String::new();
    for c in plain_letters(&last.to_lowercase()).chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.trim_matches('-').chars().take(MAX_REPO_NAME).collect();
    let name = name.trim_end_matches('-');
    if name.is_empty() { "repo".to_owned() } else { name.to_owned() }
}

/// Add a repository to a project: the user alone, on a project that is open, under a name that is free.
/// `held` are the repositories more the project already has. That the path is nobody else's is the
/// store's to read.
pub fn check_repo_add(
    actor: &Actor,
    project: &Project,
    name: &str,
    held: &[Repository],
) -> Result<(), Error> {
    check_admin(actor)?;
    project_open(project)?;
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.chars().count() > MAX_REPO_NAME || !name.chars().all(allowed) {
        return Err(invalid(format!(
            "`{name}` is not a repository's name: use a-z, 0-9 and `-`, at most {MAX_REPO_NAME} characters"
        )));
    }
    if held.iter().any(|repository| repository.name == name) {
        return Err(conflict(format!(
            "project `{}` already has a repository named `{name}`: use another name",
            project.slug
        )));
    }
    if held.len() >= MAX_REPOS {
        return Err(invalid(format!(
            "a project holds at most {MAX_REPOS} repositories more: remove one first"
        )));
    }
    Ok(())
}

/// Change a repository's branch or check command, or remove it: the user alone, on an open project.
pub fn check_repo_change(actor: &Actor, project: &Project) -> Result<(), Error> {
    check_admin(actor)?;
    project_open(project)
}

/// A card changes repository only before it has run: its branch is in the repository it ran in.
pub fn check_card_repo(card: &Card, has_run: bool) -> Result<(), Error> {
    if !has_run {
        return Ok(());
    }
    Err(match &card.repo {
        Some(name) => conflict(format!(
            "card {} has already run in `{name}`: its branch is there. Make a card in the other repository",
            card.id
        )),
        None => conflict(format!(
            "card {} has already run in the project's own repository: its branch is there. \
             Make a card in the other repository",
            card.id
        )),
    })
}
