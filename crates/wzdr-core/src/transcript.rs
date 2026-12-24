//! What a session does, in the words of no harness: each adapter says it in steps, the page and the
//! live line draw them. Pure: the log is read by the engine, line by line, through the adapters.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{CardId, RunId, Timestamp};

/// The entries told; a longer session is told by its end.
pub const MAX_ENTRIES: usize = 400;
/// The characters told of one answer of a tool: its head and its end.
pub const MAX_OUTPUT: usize = 4_000;
/// The characters told of one text, or of one command.
pub const MAX_TEXT: usize = 20_000;

/// One thing a session did, as its adapter reads it on a line of its output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The agent's own words; `more`: they go on from the ones before.
    Says { text: String, more: bool },
    /// A tool is called. `id` is what its answer will name.
    Does { id: String, action: Action },
    /// The answer to a call.
    Answers { id: String, output: String, ok: bool },
}

/// What a tool is called for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Runs {
        command: String,
        /// The agent's own words for it, when the harness has it write some.
        #[serde(default)]
        about: Option<String>,
        /// What the command is for, when it is known.
        #[serde(default)]
        purpose: Option<Purpose>,
    },
    Reads {
        path: String,
    },
    Edits {
        path: String,
    },
    Searches {
        pattern: String,
    },
    /// An address, or what is looked for.
    Browses {
        what: String,
    },
    /// Any other tool, by its name.
    Uses {
        tool: String,
    },
}

/// What a command is for, told from its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Tests,
    Commits,
    /// It speaks to the board: the card, its comments, its requests.
    Board,
}

/// Where a session works: these heads are taken off the paths it names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// The folders whose files are told by their name inside: the worktree first.
    pub roots: Vec<String>,
    /// The project's own check: a command that runs it runs the tests.
    pub check: Option<String>,
}

impl Action {
    /// A command, its purpose read from its words.
    pub fn runs(command: &str, about: Option<&str>) -> Action {
        Action::Runs {
            command: command.to_owned(),
            about: about.map(str::trim).filter(|a| !a.is_empty()).map(str::to_owned),
            purpose: purpose(command),
        }
    }

    /// The action as it is told: its paths from where the session works, and nothing too long.
    pub fn told(self, places: &Places) -> Action {
        let short = |path: String| clipped(&places.short(&path), MAX_TEXT);
        match self {
            Action::Runs { command, about, purpose } => {
                let checks = places.check.as_deref().map(str::trim).filter(|c| !c.is_empty());
                let tests = checks.is_some_and(|check| spoken(&command).contains(check));
                Action::Runs {
                    purpose: if tests { Some(Purpose::Tests) } else { purpose },
                    command: clipped(&places.at_home(&command), MAX_TEXT),
                    about,
                }
            }
            Action::Reads { path } => Action::Reads { path: short(path) },
            Action::Edits { path } => Action::Edits { path: short(path) },
            Action::Searches { pattern } => {
                Action::Searches { pattern: clipped(&pattern, MAX_TEXT) }
            }
            Action::Browses { what } => Action::Browses { what: clipped(&what, MAX_TEXT) },
            Action::Uses { tool } => Action::Uses { tool: clipped(&tool, MAX_TEXT) },
        }
    }
}

impl Places {
    fn short(&self, path: &str) -> String {
        self.roots
            .iter()
            .filter_map(|root| path.strip_prefix(root.as_str())?.strip_prefix('/'))
            .find(|rest| !rest.is_empty())
            .unwrap_or(path)
            .to_owned()
    }

    /// A command without its walk to where the session already is: `cd <root> && …`.
    fn at_home(&self, command: &str) -> String {
        let walk = |root: &String| command.strip_prefix("cd ")?.strip_prefix(root.as_str());
        match self.roots.iter().find_map(walk) {
            Some(rest) if rest.starts_with('/') => format!("cd {}", &rest[1..]),
            Some(rest) => rest.strip_prefix(" && ").unwrap_or(command).to_owned(),
            None => command.to_owned(),
        }
    }
}

/// The words of a command a shell runs: what it is fed (`<<`) are a text, whatever it quotes.
fn spoken(command: &str) -> &str {
    command.split("<<").next().unwrap_or(command)
}

/// What a command is for. A line does several things: its tests are told before its commit, the board
/// only when the line opens on it, and a word counts only where a command starts.
fn purpose(command: &str) -> Option<Purpose> {
    let mut found = None;
    let mut first = true;
    for part in spoken(command).split(['\n', ';', '|', '&', '(']) {
        let mut words = part.split_whitespace().peekable();
        while words.next_if(|word| opens(word)).is_some() {}
        let words: Vec<&str> = words.collect();
        match words.as_slice() {
            [] | ["cd" | "echo" | "set" | "export" | "mkdir", ..] => continue,
            words if tests(words) => return Some(Purpose::Tests),
            ["git", "commit", ..] => found = Some(Purpose::Commits),
            [program, ..] if first && program.rsplit('/').next() == Some("wzdr") => {
                found = Some(Purpose::Board);
            }
            _ => {}
        }
        first = false;
    }
    found
}

/// What stands before a command's own name: a variable, a limit of time.
fn opens(word: &str) -> bool {
    let number = word.trim_end_matches(['s', 'm']);
    matches!(word, "timeout" | "time" | "env" | "command" | "exec" | "{" | "!" | "then" | "do")
        || word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        || (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

fn tests(words: &[&str]) -> bool {
    let program = words.first().and_then(|word| word.rsplit('/').next()).unwrap_or_default();
    let rest = words.get(1..).unwrap_or_default();
    // Its options are not what a tool is asked: `npm --prefix app test`.
    let asks = |name: &str| rest.contains(&name);
    match program {
        "pytest" | "vitest" | "jest" | "ctest" | "phpunit" | "rspec" | "tox" => true,
        "cargo" => asks("test") || asks("nextest"),
        "go" | "npm" | "pnpm" | "yarn" | "bun" | "deno" | "make" | "just" | "mvn" | "gradle"
        | "dotnet" | "mix" | "swift" | "bazel" | "rake" => {
            rest.iter().any(|word| *word == "test" || *word == "check" || word.starts_with("test:"))
        }
        "npx" => ["vitest", "jest", "playwright"].iter().any(|name| asks(name)),
        "python" | "python3" | "uv" | "poetry" | "node" => rest.iter().any(|word| {
            let file = word.rsplit('/').next().unwrap_or(word);
            matches!(*word, "pytest" | "unittest" | "--test")
                || (file.contains("test") && file.contains('.'))
        }),
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Answered {
    /// Nothing came back: the tool works, or the session ended before.
    NotYet,
    Ok,
    Failed,
}

/// One line of the thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// The agent's words, in Markdown.
    Said { text: String },
    Did {
        action: Action,
        answered: Answered,
        /// What the tool gave back; its middle is left out when it is long.
        output: String,
        /// How many characters were left out.
        cut: u32,
    },
    /// What a program printed that is no word of the agent: a check, a crash.
    Printed { text: String, cut: u32 },
    /// The harness could not go on.
    Trouble { text: String },
    /// A turn ended, and the session went on with another one.
    Turn,
}

/// What a run did, for a reader who knows no harness.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct Transcript {
    pub entries: Vec<Entry>,
    /// How many entries came before the first one told.
    pub earlier: u32,
    /// The files its tools wrote, in the order of their first change.
    pub touched: Vec<String>,
}

/// Puts the steps of a session together.
#[derive(Debug, Default)]
pub struct Reader {
    places: Places,
    entries: Vec<Entry>,
    /// The calls without an answer: their id and their entry.
    open: Vec<(String, usize)>,
    touched: Vec<String>,
}

impl Reader {
    pub fn new(places: Places) -> Reader {
        Reader { places, ..Reader::default() }
    }

    pub fn step(&mut self, step: Step) {
        match step {
            Step::Says { text, more } => match self.entries.last_mut() {
                Some(Entry::Said { text: before }) if more => before.push_str(&text),
                _ => self.entries.push(Entry::Said { text }),
            },
            Step::Does { id, action } => {
                let action = action.told(&self.places);
                if let Action::Edits { path } = &action
                    && !self.touched.contains(path)
                {
                    self.touched.push(path.clone());
                }
                self.open.push((id, self.entries.len()));
                self.entries.push(Entry::Did {
                    action,
                    answered: Answered::NotYet,
                    output: String::new(),
                    cut: 0,
                });
            }
            Step::Answers { id, output: text, ok } => {
                let Some(at) = self.open.iter().rposition(|(open, _)| *open == id) else { return };
                let (_, entry) = self.open.remove(at);
                if let Some(Entry::Did { answered, output, cut, .. }) = self.entries.get_mut(entry)
                {
                    *answered = if ok { Answered::Ok } else { Answered::Failed };
                    (*output, *cut) = middle_out(plain(&text).trim_end(), MAX_OUTPUT);
                }
            }
        }
    }

    /// A line that is no event of the harness.
    pub fn printed(&mut self, line: &str) {
        let line = plain(line);
        match self.entries.last_mut() {
            Some(Entry::Printed { text, .. }) => {
                text.push('\n');
                text.push_str(line.trim_end());
            }
            _ if line.trim().is_empty() => {}
            _ => self.entries.push(Entry::Printed { text: line.trim_end().to_owned(), cut: 0 }),
        }
    }

    pub fn trouble(&mut self, text: &str) {
        self.entries.push(Entry::Trouble { text: clipped(&plain(text), MAX_TEXT) });
    }

    pub fn turn(&mut self) {
        if !matches!(self.entries.last(), None | Some(Entry::Turn)) {
            self.entries.push(Entry::Turn);
        }
    }

    pub fn finish(mut self) -> Transcript {
        // A turn is told between two: the run says how it ended.
        while matches!(self.entries.last(), Some(Entry::Turn)) {
            self.entries.pop();
        }
        for entry in &mut self.entries {
            match entry {
                Entry::Said { text } => *text = clipped(text.trim(), MAX_TEXT),
                Entry::Printed { text, cut } => {
                    (*text, *cut) = middle_out(text.trim_end(), MAX_OUTPUT);
                }
                _ => {}
            }
        }
        self.entries.retain(|entry| !matches!(entry, Entry::Said { text } if text.is_empty()));
        let earlier = self.entries.len().saturating_sub(MAX_ENTRIES);
        self.entries.drain(..earlier);
        Transcript {
            entries: self.entries,
            earlier: u32::try_from(earlier).unwrap_or(u32::MAX),
            touched: self.touched,
        }
    }
}

/// What a session is at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Doing {
    /// It started and has said nothing yet.
    Starts,
    /// A tool answered, or a turn began: the model works.
    Thinks,
    /// The agent is writing.
    Writes,
    Does {
        #[serde(flatten)]
        action: Action,
    },
}

/// What an active run is doing, and since when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Activity {
    #[schema(value_type = i64)]
    pub run: RunId,
    #[schema(value_type = i64)]
    pub card: CardId,
    pub doing: Doing,
    #[schema(value_type = i64)]
    pub since: Timestamp,
}

/// What a session is at after a step. A command is told by its first words: the line is one line.
pub fn doing(step: &Step, places: &Places) -> Doing {
    const MAX_LIVE: usize = 200;
    match step {
        Step::Says { .. } => Doing::Writes,
        Step::Answers { .. } => Doing::Thinks,
        Step::Does { action, .. } => Doing::Does {
            action: match action.clone().told(places) {
                Action::Runs { command, about, purpose } => Action::Runs {
                    command: clipped(command.lines().next().unwrap_or_default(), MAX_LIVE),
                    about: about.map(|about| clipped(&about, MAX_LIVE)),
                    purpose,
                },
                other => other,
            },
        },
    }
}

/// A text without what a terminal reads as orders: its colours, its cursor.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            // `ESC [ … letter`
            Some('[') => while chars.next().is_some_and(|c| !('\u{40}'..='\u{7e}').contains(&c)) {},
            // `ESC ] … BEL`, or `… ESC \`
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out.replace("\r\n", "\n")
}

fn clipped(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// The head and the end of a long text, and how many characters are left out between them.
fn middle_out(text: &str, max: usize) -> (String, u32) {
    let count = text.chars().count();
    if count <= max {
        return (text.to_owned(), 0);
    }
    // The end of an output says how it went: it gets the larger part.
    let head = max / 4;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - (max - head)).collect();
    (format!("{start}\n…\n{end}"), u32::try_from(count - max).unwrap_or(u32::MAX))
}
