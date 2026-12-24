//! What a card changes in its repository, as a page shows it before the user validates.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// What there is to read of a card's work. What git cannot tell is a state with its reason, never a
/// refusal: the panel has something to say in every case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CardChanges {
    /// No run worked on the card yet.
    None,
    /// The card's branch, against where it left the main one.
    Branch(ChangeSet),
    /// What the main branch took. `last_only`: the merge was recorded by a version that did not say
    /// where the main branch was, so only its last commit is told.
    Merged {
        last_only: bool,
        #[serde(flatten)]
        set: ChangeSet,
    },
    /// The card was closed with nothing of its own for the main branch.
    Nothing,
    /// The card worked on a branch the repository no longer has.
    Gone { branch: String },
    /// git could not say: the repository moved, a commit is lost, or there is too much to list.
    Unreadable { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct ChangeSet {
    pub base: String,
    pub head: String,
    /// Oldest first; the last ones when there are too many to tell.
    pub commits: Vec<ChangeCommit>,
    pub commit_count: u32,
    /// By path; the first ones when there are too many to tell.
    pub files: Vec<ChangedFile>,
    pub file_count: u32,
    /// Over all the files, told or not.
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChangeCommit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    #[schema(value_type = i64)]
    pub at: crate::model::Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChangedFile {
    pub path: String,
    /// The name it had, for a file renamed.
    pub from: Option<String>,
    pub kind: ChangeKind,
    /// None for a file git does not compare line by line: an image, an archive, a very large one.
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

/// The lines one file changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FileLines {
    /// `cut`: the file changes more lines than are told.
    Lines { hunks: Vec<LineHunk>, cut: bool },
    /// A file git does not compare line by line.
    Binary,
    /// Its name, its permissions or an empty file: no line changed.
    NoLine,
    /// Nothing to tell of it any more, or its name cannot be written here.
    Absent,
}

/// Lines that follow each other. Each opens on ` `, `+`, `-` or `\`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LineHunk {
    pub old_start: u32,
    pub new_start: u32,
    pub heading: String,
    pub lines: Vec<String>,
}

/// What the main branch took of a card, as its merge recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    /// Where the main branch was before; none for a merge recorded without it.
    pub base: Option<String>,
    pub sha: String,
}
