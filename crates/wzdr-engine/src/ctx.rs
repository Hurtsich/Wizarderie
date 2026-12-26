//! What every part of the engine works with: the store, the harnesses, the folders of the tool's
//! home, and the runs that are live.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::{Notify, watch};
use wzdr_core::config::Config;
use wzdr_core::error::Error;
use wzdr_core::model::{Card, EndCause, Project, ProjectId, Repository, RunId, RunKind, Timestamp};
use wzdr_core::snapshot::SandboxState;
use wzdr_core::transcript::Doing;
use wzdr_git::{GitError, Repo};
use wzdr_harness::{HarnessSet, HostEnv, Probe};
use wzdr_sandbox::{Backend, detect, self_test};
use wzdr_store::Store;

use crate::forge::Forge;
use crate::supervisor::Stdin;
use crate::{HANDOVER_GRACE_MS, RECALL_GRACE_MS, SANDBOX_OK_FOR_MS};

/// How long a probe of a harness, or a failed self-test of the sandbox, is believed.
const PROBE_FOR: Duration = Duration::from_secs(60);
/// The longest slug of a card's `work/` folder.
const SLUG_MAX: usize = 40;

pub struct Ctx {
    pub store: Arc<Store>,
    pub harnesses: HarnessSet,
    pub home: PathBuf,
    pub config: Config,
    backend: Mutex<Backend>,
    pub host: HostEnv,
    pub(crate) live: Mutex<BTreeMap<RunId, Live>>,
    /// Ask for a tick now.
    pub(crate) poked: Notify,
    /// A live run is gone.
    pub(crate) ended: Notify,
    pub(crate) recall_grace_ms: AtomicU64,
    pub(crate) handover_grace_ms: AtomicU64,
    /// How long a passed self-test of the sandbox is believed (the tests' hook).
    pub(crate) sandbox_ok_for_ms: AtomicU64,
    /// When the dispatcher's loop last went round.
    pub(crate) ticked_at: Mutex<Option<Timestamp>>,
    probes: Mutex<BTreeMap<String, (Instant, Probe)>>,
    sandbox: Mutex<Option<(Instant, SandboxState)>>,
    /// The repositories, by path, that were opened once.
    pub(crate) ready: Mutex<BTreeSet<String>>,
    pub(crate) forge: Forge,
}

/// A run this process supervises.
pub(crate) struct Live {
    pub kind: RunKind,
    /// `None` for a merge.
    pub harness: Option<String>,
    /// The session's input, while it is open.
    pub stdin: Arc<Mutex<Option<Stdin>>>,
    /// Something happened to the card.
    pub wake: Arc<Notify>,
    pub stop: watch::Sender<bool>,
    /// Why it was told to stop; the first reason stands.
    pub stop_cause: Arc<OnceLock<EndCause>>,
    pub card: i64,
    /// The commit a review run reads.
    pub reviewed: Option<String>,
    /// What it is doing, and since when. Kept here alone: it changes at each line of the log, and
    /// nothing of it is worth remembering once the run is over.
    pub doing: Doing,
    pub doing_since: Timestamp,
}

impl Live {
    pub(crate) fn new(card: i64, kind: RunKind, harness: Option<String>) -> Live {
        Live {
            kind,
            harness,
            stdin: Arc::default(),
            wake: Arc::default(),
            stop: watch::Sender::new(false),
            stop_cause: Arc::default(),
            card,
            reviewed: None,
            doing: Doing::Starts,
            doing_since: 0,
        }
    }

    /// The same thing done again is not a new one: only the first of the words of a text counts.
    pub(crate) fn does(&mut self, doing: Doing, now: Timestamp) {
        if self.doing != doing {
            self.doing = doing;
            self.doing_since = now;
        }
    }

    pub(crate) fn stop(&self, cause: EndCause) {
        // The first reason stands: a run stopped by hand is not renamed by a shutdown.
        let _ = self.stop_cause.set(cause);
        self.stop.send_replace(true);
    }
}

impl Ctx {
    pub fn new(
        store: Arc<Store>,
        harnesses: HarnessSet,
        home: PathBuf,
        config: Config,
        backend: Backend,
        host: HostEnv,
    ) -> Ctx {
        Ctx {
            store,
            harnesses,
            home,
            config,
            backend: Mutex::new(backend),
            host,
            live: Mutex::default(),
            poked: Notify::new(),
            ended: Notify::new(),
            recall_grace_ms: AtomicU64::new(RECALL_GRACE_MS),
            handover_grace_ms: AtomicU64::new(HANDOVER_GRACE_MS),
            sandbox_ok_for_ms: AtomicU64::new(SANDBOX_OK_FOR_MS),
            ticked_at: Mutex::default(),
            probes: Mutex::default(),
            sandbox: Mutex::default(),
            ready: Mutex::default(),
            forge: Forge::default(),
        }
    }

    pub fn now(&self) -> Timestamp {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Timestamp::try_from(since.as_millis()).unwrap_or(Timestamp::MAX)
    }

    /// When the dispatcher's loop last went round; none before its first tick.
    pub fn ticked_at(&self) -> Option<Timestamp> {
        *lock(&self.ticked_at)
    }

    pub fn run_dir(&self, run: RunId) -> PathBuf {
        self.home.join("runs").join(run.to_string())
    }

    pub fn objects_root(&self) -> PathBuf {
        self.home.join("objects")
    }

    /// `<home>/projects/<slug>`.
    pub fn project_dir(&self, slug: &str) -> PathBuf {
        self.home.join("projects").join(slug)
    }

    /// The card's kitchen, `work/<id>-<slug>`: made once, and never renamed with the card.
    pub fn work_dir(&self, project: &Project, card: &Card) -> Result<PathBuf, Error> {
        let root = self.project_dir(&project.slug).join("work");
        create_dir(&root)?;
        let prefix = format!("{}-", card.id);
        let entries = std::fs::read_dir(&root)
            .map_err(|e| Error::Internal(format!("cannot read {}: {e}", root.display())))?;
        let found = entries.flatten().find(|entry| {
            entry.file_name().to_string_lossy().starts_with(&prefix) && entry.path().is_dir()
        });
        if let Some(entry) = found {
            return Ok(entry.path());
        }
        let dir = root.join(format!("{prefix}{}", slug(&card.title)));
        create_dir(&dir)?;
        Ok(dir)
    }

    pub fn repo(&self, project: &Project) -> Result<Repo, Error> {
        Repo::open(std::path::Path::new(&project.repo), &project.main_branch).map_err(git_error)
    }

    pub fn poke(&self) {
        self.poked.notify_one();
    }

    fn project(&self, id: ProjectId) -> Result<Project, Error> {
        self.store
            .projects()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::NotFound(format!("there is no project {id}")))
    }

    /// The card's project as the engine works on it: when the card names a repository more, `repo`,
    /// `main_branch` and `verify_cmd` are that repository's. Everything else — the id, the slug, the
    /// folders of the deliverables and the work — is the project's (plan I3 §7.3).
    pub(crate) fn project_of(&self, card: &Card) -> Result<Project, Error> {
        let project = self.project(card.project_id)?;
        match &card.repo {
            Some(name) => Ok(in_repository(&project, &self.store.repo(&project.slug, name)?)),
            None => Ok(project),
        }
    }

    /// The project once for each of its repositories, its own first: what the clean-up visits.
    pub(crate) fn checkouts(&self, project: &Project) -> Result<Vec<Project>, Error> {
        let mut all = vec![project.clone()];
        for repository in self.store.repos(&project.slug)? {
            all.push(in_repository(project, &repository));
        }
        Ok(all)
    }

    /// The host as the adapter `harness` is to see it: with what the configuration says of it.
    pub(crate) fn host_for(&self, harness: &str) -> HostEnv {
        let mut host = self.host.clone();
        if let Some(configured) = self.config.harness.get(harness) {
            host.program_override.clone_from(&configured.program);
            host.auth_mode.clone_from(&configured.auth);
        }
        host
    }

    /// Where the agents reach the board: the port of the running server, else the configured one.
    pub(crate) fn server_url(&self) -> String {
        let running = std::fs::read(self.home.join("server.json"))
            .ok()
            .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
            .and_then(|server| server.get("port")?.as_u64());
        let port = running.unwrap_or_else(|| u64::from(self.config.server.port));
        format!("http://127.0.0.1:{port}")
    }

    pub(crate) fn probe(&self, harness: &str) -> Option<Probe> {
        let adapter = self.harnesses.get(harness)?;
        let mut probes = lock(&self.probes);
        if let Some((at, probe)) = probes.get(harness)
            && at.elapsed() < PROBE_FOR
        {
            return Some(probe.clone());
        }
        let probe = adapter.probe(&self.host_for(harness));
        probes.insert(harness.to_owned(), (Instant::now(), probe.clone()));
        Some(probe)
    }

    /// The next `probe` of every harness asks the adapter again.
    pub(crate) fn forget_probes(&self) {
        lock(&self.probes).clear();
    }

    /// The sandbox program the runs are wrapped in.
    pub(crate) fn backend(&self) -> Backend {
        lock(&self.backend).clone()
    }

    /// The sandbox's program, looked for again: what was not installed or not allowed when the
    /// server started may be by now. The one place the engine re-reads the machine for it.
    fn look_for_sandbox_again(&self) {
        *lock(&self.backend) = detect();
    }

    /// While the sandbox does not run: looks for its program again, and the next `sandbox_state`
    /// tries it again. What was not installed or not allowed when the server started may be by now.
    pub(crate) fn forget_failed_sandbox(&self) {
        let mut held = lock(&self.sandbox);
        if held.as_ref().is_some_and(|(_, state)| !state.ok) {
            self.look_for_sandbox_again();
            *held = None;
        }
    }

    /// Whether the sandbox runs here. A success is believed for its while too — a sandbox that
    /// breaks under a running server is found by the next read after it, without a restart — and a
    /// failure for `PROBE_FOR`: a broken sandbox is not tried again at every read, but its retry
    /// looks for the program again, and when it mends the incident closes by itself.
    pub(crate) fn sandbox_state(&self) -> SandboxState {
        let mut held = lock(&self.sandbox);
        if let Some((at, state)) = held.as_ref() {
            let believed_for = if state.ok {
                Duration::from_millis(self.sandbox_ok_for_ms.load(Ordering::Relaxed))
            } else {
                PROBE_FOR
            };
            if at.elapsed() < believed_for {
                return state.clone();
            }
        }
        // The retry of a failure looks for the program again: what was not installed or not
        // allowed when the server started may be mended by now.
        if held.as_ref().is_some_and(|(_, state)| !state.ok) {
            self.look_for_sandbox_again();
        }
        let state = match self_test(&self.backend()) {
            Ok(()) => SandboxState { ok: true, detail: String::new() },
            Err(error) => SandboxState { ok: false, detail: error.to_string() },
        };
        *held = Some((Instant::now(), state.clone()));
        state
    }

    /// The signal a live run's commands watch; a run that is not live is never told to stop. For the
    /// merge queue's `run_sandboxed`.
    #[allow(dead_code)]
    pub(crate) fn stop_signal(&self, run: RunId) -> watch::Receiver<bool> {
        match lock(&self.live).get(&run) {
            Some(live) => live.stop.subscribe(),
            None => watch::channel(false).1,
        }
    }
}

/// `project` with the three members of `repository` in place of its own.
pub(crate) fn in_repository(project: &Project, repository: &Repository) -> Project {
    Project {
        repo: repository.path.clone(),
        main_branch: repository.main_branch.clone(),
        verify_cmd: repository.verify_cmd.clone(),
        ..project.clone()
    }
}

/// A poisoned lock guards no broken state here: every value is replaced whole.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn create_dir(path: &std::path::Path) -> Result<(), Error> {
    std::fs::create_dir_all(path)
        .map_err(|e| Error::Internal(format!("cannot create {}: {e}", path.display())))
}

pub(crate) fn git_error(error: GitError) -> Error {
    Error::Internal(error.to_string())
}

/// The title as a folder's name: lower-case letters, digits and `-`, [`SLUG_MAX`] at most. An accented
/// letter is written plain, and the name stops between two words: only a first word longer than the
/// whole name is cut.
fn slug(title: &str) -> String {
    let title = plain_letters(&title.to_lowercase());
    let mut slug = String::new();
    for word in title.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        if slug.is_empty() {
            slug.push_str(&word[..word.len().min(SLUG_MAX)]);
        } else if slug.len() + 1 + word.len() <= SLUG_MAX {
            slug.push('-');
            slug.push_str(word);
        } else {
            break;
        }
    }
    if slug.is_empty() { "card".to_owned() } else { slug }
}

/// `text`, in lower case, with its Latin letters in ASCII (Latin-1, Latin Extended-A, `ș` and `ț`). An
/// accent written as a mark after its letter is dropped. Any other character is left as it is.
fn plain_letters(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        plain.push_str(match c {
            '\u{300}'..='\u{36f}' => "",
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'ĥ' | 'ħ' => "h",
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'ĵ' => "j",
            'ķ' | 'ĸ' => "k",
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
            'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' | 'ŋ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'ŕ' | 'ŗ' | 'ř' => "r",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ſ' => "s",
            'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'ŵ' => "w",
            'ý' | 'ÿ' | 'ŷ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            'æ' => "ae",
            'œ' => "oe",
            'ß' => "ss",
            'þ' => "th",
            'ĳ' => "ij",
            _ => {
                plain.push(c);
                continue;
            }
        });
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn accents_are_written_in_plain_letters() {
        assert_eq!(slug("Un aperçu imprimable"), "un-apercu-imprimable");
        assert_eq!(slug("L’Œuvre : Ça, Éléphant à Noël"), "l-oeuvre-ca-elephant-a-noel");
        assert_eq!(
            slug("Straße, Ægir, Łódź, İstanbul, Știință"),
            "strasse-aegir-lodz-istanbul-stiinta"
        );
        assert_eq!(slug("àáâãäåāăą çćĉċč ďđð èéêëēĕėęě"), "aaaaaaaaa-ccccc-ddd-eeeeeeeee");
        assert_eq!(slug("ĝğġģ ĥħ ìíîïĩīĭįı ĵ ķĸ ĺļľŀł"), "gggg-hh-iiiiiiiii-j-kk-lllll");
        assert_eq!(slug("ñńņňŉŋ òóôõöøōŏő ŕŗř śŝşšșſ"), "nnnnnn-ooooooooo-rrr-ssssss");
        assert_eq!(slug("ţťŧț ùúûüũūŭůűų ŵ ýÿŷ źżž þ ĳ"), "tttt-uuuuuuuuuu-w-yyy-zzz-th-ij");
    }

    #[test]
    fn a_decomposed_accent_cuts_no_word() {
        assert_eq!(slug("aperc\u{327}u de\u{301}ja\u{300}"), "apercu-deja");
    }

    #[test]
    fn a_long_title_stops_between_two_words() {
        let fits = format!("{} {}", "a".repeat(20), "b".repeat(19));
        assert_eq!(slug(&fits), fits.replace(' ', "-"));
        let over = format!("{} {} c", "a".repeat(20), "b".repeat(20));
        assert_eq!(slug(&over), "a".repeat(20));
    }

    #[test]
    fn a_first_word_longer_than_the_name_is_the_one_word_cut() {
        assert_eq!(slug(&format!("{} b", "a".repeat(41))), "a".repeat(40));
    }

    #[test]
    fn a_title_with_no_latin_letter_still_names_a_folder() {
        assert_eq!(slug("Предпросмотр — 预览 !"), "card");
        assert_eq!(slug(""), "card");
    }
}
