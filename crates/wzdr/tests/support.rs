//! A temporary home and repository, `wzdr serve` on a free port with the fake harness, and the
//! command line run against it.
#![allow(clippy::unwrap_used, clippy::expect_used)]
// Each test file uses its own part of these.
#![allow(dead_code, clippy::new_without_default)]

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

pub const WZDR: &str = env!("CARGO_BIN_EXE_wzdr");
const WAIT: Duration = Duration::from_secs(30);
/// No harness of the machine's user is on it.
pub const PATH: &str = "/usr/local/bin:/usr/bin:/bin";
/// The homes the binaries of the earlier versions wrote, as text (`scripts/upgrade-fixture.sh`).
pub const HOMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/homes");
/// What stands for a repository's path in a home's dump: the project's own, then the second
/// project's, then the repository more.
pub const HOME_REPOS: [&str; 3] = ["{{REPO}}", "{{REPO2}}", "{{REPO3}}"];
/// The export of each, and the folder `Rig::from_home` makes it again in.
const HOME_EXPORTS: [(&str, &str); 3] =
    [("repo.txt", "repo"), ("repo2.txt", "repo2"), ("repo3.txt", "repo3")];

pub struct Rig {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub repo: PathBuf,
    server: Option<Child>,
}

/// What a command answered.
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl From<Output> for Ran {
    fn from(out: Output) -> Ran {
        Ran {
            code: out.status.code().unwrap_or(-1),
            out: String::from_utf8(out.stdout).unwrap(),
            err: String::from_utf8(out.stderr).unwrap(),
        }
    }
}

impl Ran {
    pub fn ok(self) -> String {
        assert_eq!(self.code, 0, "stdout: {}\nstderr: {}", self.out, self.err);
        self.out
    }

    pub fn json(self) -> Value {
        serde_json::from_str(&self.ok()).unwrap()
    }
}

impl Rig {
    /// An empty folder of its own: `(the handle that removes it, its real path)`.
    fn root() -> (tempfile::TempDir, PathBuf) {
        // Not under `/tmp`: a sandbox mounts the run's own folder there.
        let dir = tempfile::Builder::new()
            .prefix("wzdr-")
            .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
            .unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("user")).unwrap();
        (dir, root)
    }

    /// A home and a repository with one commit; no server.
    pub fn bare() -> Rig {
        let (dir, root) = Rig::root();
        let (home, repo) = (root.join("home"), root.join("repo"));
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@wzdr.invalid"]);
        std::fs::write(repo.join("README.md"), "demo\n").unwrap();
        git(&repo, &["add", "README.md"]);
        git(&repo, &["commit", "-qm", "start"]);
        Rig { _dir: dir, root, home, repo, server: None }
    }

    pub fn new() -> Rig {
        let mut rig = Rig::bare();
        rig.serve();
        rig
    }

    /// The home version `version` wrote (`"v0.1.0"`…), made again in a temporary folder; no server.
    ///
    /// Each repository is imported from its export and checked out on `main`, in `repo`, `repo2` and
    /// `repo3` of the rig's root; the dump is loaded with their paths in place of [`HOME_REPOS`];
    /// `config.toml` and `skills/` are copied as they are. The dump holds no token: the first start
    /// issues new ones.
    pub fn from_home(version: &str) -> Rig {
        let from = Path::new(HOMES).join(version);
        let (dir, root) = Rig::root();
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let mut dump = std::fs::read_to_string(from.join("db.sql")).unwrap();
        for ((export, folder), placeholder) in HOME_EXPORTS.into_iter().zip(HOME_REPOS) {
            let Ok(export) = std::fs::File::open(from.join(export)) else {
                assert!(
                    !dump.contains(placeholder),
                    "{version} names {placeholder}, and has no {folder}"
                );
                continue;
            };
            let repo = root.join(folder);
            std::fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Test"]);
            git(&repo, &["config", "user.email", "test@wzdr.invalid"]);
            let imported = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["fast-import", "--quiet"])
                .stdin(export)
                .output()
                .unwrap();
            assert!(imported.status.success(), "{}", String::from_utf8_lossy(&imported.stderr));
            git(&repo, &["checkout", "-q", "-f", "main"]);
            assert_eq!(dump.matches(placeholder).count(), 1, "{version}: {placeholder}");
            dump = dump.replace(placeholder, repo.to_str().unwrap());
        }
        let database = rusqlite::Connection::open(home.join("wzdr.db")).unwrap();
        // A dump is in the order of the tables, not of what points at what.
        database.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        database.execute_batch(&dump).unwrap();
        drop(database);
        std::fs::copy(from.join("config.toml"), home.join("config.toml")).unwrap();
        copy_folder(&from.join("skills"), &home.join("skills"));
        Rig { _dir: dir, root: root.clone(), home, repo: root.join("repo"), server: None }
    }

    /// With the repository registered as the project `repo`.
    pub fn with_project() -> Rig {
        let rig = Rig::new();
        rig.run(&["init"]).ok();
        rig
    }

    /// `wzdr` with nothing of the caller's environment.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(WZDR);
        command
            .args(args)
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("user"))
            .env("LANG", "C.UTF-8")
            .env("WZDR_HOME", &self.home)
            .env("WZDR_FAKE_HARNESS", "1")
            .current_dir(&self.repo)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    pub fn run(&self, args: &[&str]) -> Ran {
        self.command(args).output().unwrap().into()
    }

    pub fn run_as(&self, token: &str, args: &[&str]) -> Ran {
        self.command(args).env("WZDR_TOKEN", token).output().unwrap().into()
    }

    /// With `input` on standard input.
    pub fn feed(&self, mut command: Command, input: &str) -> Ran {
        let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait_with_output().unwrap().into()
    }

    /// `wzdr serve --port 0`, once it answers.
    pub fn serve(&mut self) {
        let log = std::fs::File::create(self.root.join("serve.log")).unwrap();
        let mut command = self.command(&["serve", "--port", "0"]);
        command.stdout(Stdio::null()).stderr(log);
        let child = command.spawn().unwrap();
        let pid = u64::from(child.id());
        self.server = Some(child);
        wait("the server", || {
            let info = self.server_json()?;
            (info["pid"] == pid && self.try_get("/api/health", None).is_some()).then_some(())
        });
    }

    pub fn server_json(&self) -> Option<Value> {
        serde_json::from_slice(&std::fs::read(self.home.join("server.json")).ok()?).ok()
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.server_json().unwrap()["port"])
    }

    pub fn token(&self) -> String {
        read_trimmed(&self.home.join("token"))
    }

    pub fn lead_token(&self) -> String {
        read_trimmed(&self.home.join("lead.token"))
    }

    /// The server's child process, when this rig started it.
    pub fn server_mut(&mut self) -> &mut Child {
        self.server.as_mut().unwrap()
    }

    fn try_get(&self, path: &str, token: Option<&str>) -> Option<String> {
        let mut request = ureq::get(format!("{}{path}", self.url()));
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        request.call().ok()?.body_mut().read_to_string().ok()
    }

    /// The body of `GET path`, as the user.
    pub fn body(&self, path: &str) -> String {
        self.try_get(path, Some(&self.token())).unwrap_or_else(|| panic!("GET {path}"))
    }

    pub fn get(&self, path: &str) -> Value {
        serde_json::from_str(&self.body(path)).unwrap()
    }

    pub fn card(&self, id: i64) -> Value {
        self.get(&format!("/api/cards/{id}"))
    }

    /// The kinds of the journal, oldest first.
    pub fn journal(&self) -> Vec<String> {
        let events = self.get("/api/events?limit=1000");
        let events = events.as_array().unwrap().iter();
        events.map(|e| e["kind"].as_str().unwrap().to_owned()).collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // A detached server is nobody's child: ask the command line.
        let _ = self.command(&["stop"]).output();
        if let Some(mut child) = self.server.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy_folder(&entry.path(), &target),
            false => drop(std::fs::copy(entry.path(), target).unwrap()),
        }
    }
}

/// A count the page of the homes gives for `version`: the cell of the column `` `what` `` in the
/// table of `fixtures/homes/README.md`. A scenario asserts these, never a count of its own.
pub fn held(version: &str, what: &str) -> i64 {
    let page = std::fs::read_to_string(Path::new(HOMES).join("README.md")).unwrap();
    let cells = |line: &str| -> Vec<String> {
        let cells = line.trim().trim_matches('|').split('|');
        cells.map(|cell| cell.trim().trim_matches('`').to_owned()).collect()
    };
    let mut rows = page.lines().filter(|line| line.starts_with('|')).map(cells);
    let head = rows.find(|row| row[0] == "Home").expect("the table of the homes");
    let column = head.iter().position(|name| name == what);
    let column = column.unwrap_or_else(|| panic!("the homes' page has no column `{what}`"));
    let row = rows.find(|row| row[0] == version);
    let row = row.unwrap_or_else(|| panic!("the homes' page has no row `{version}`"));
    row[column].parse().unwrap_or_else(|_| panic!("{version}, {what}: `{}`", row[column]))
}

fn read_trimmed(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().trim().to_owned()
}

/// A line on the real standard error: the test harness captures `eprintln!`, not this.
pub fn say(line: &str) {
    std::io::stderr().write_all(format!("{line}\n").as_bytes()).unwrap();
}

/// Whether the sandbox runs here; a test about it returns early when this is `false`.
pub fn sandbox() -> bool {
    match wzdr_sandbox::self_test(&wzdr_sandbox::detect()) {
        Ok(()) => true,
        Err(error) if std::env::var_os("WZDR_ALLOW_NO_SANDBOX").is_some() => {
            say(&format!("skipped, no sandbox runs here: {error}"));
            false
        }
        Err(error) => panic!("no sandbox: {error} (WZDR_ALLOW_NO_SANDBOX=1 skips)"),
    }
}

/// Polls until `found` answers, within a bound.
pub fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A pass-through in front of the server that notes each request: `METHOD /path?query`.
pub struct Recorder {
    pub url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Recorder {
    pub fn new(rig: &Rig) -> Recorder {
        let upstream = rig.url().trim_start_matches("http://").to_owned();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let noted = seen.clone();
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let (upstream, noted) = (upstream.clone(), noted.clone());
                std::thread::spawn(move || pass(client, &upstream, &noted));
            }
        });
        Recorder { url, seen }
    }

    /// The requests since the last call.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

fn pass(mut client: TcpStream, upstream: &str, seen: &Mutex<Vec<String>>) {
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        if client.read(&mut byte).unwrap_or(0) == 0 {
            return;
        }
        request.push(byte[0]);
    }
    let head = String::from_utf8(request).unwrap();
    let mut lines = head.trim_end().split("\r\n");
    let first = lines.next().unwrap();
    let (line, _) = first.rsplit_once(' ').unwrap();
    seen.lock().unwrap().push(line.to_owned());

    let mut length = 0;
    // The server refuses a `Host` that is not its own.
    let mut forwarded = format!("{first}\r\nHost: {upstream}\r\nConnection: close\r\n");
    for header in lines {
        let (name, value) = header.split_once(':').unwrap();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap();
        }
        if !name.eq_ignore_ascii_case("host") && !name.eq_ignore_ascii_case("connection") {
            forwarded.push_str(&format!("{header}\r\n"));
        }
    }
    forwarded.push_str("\r\n");
    let mut body = vec![0u8; length];
    client.read_exact(&mut body).unwrap();

    let mut server = TcpStream::connect(upstream).unwrap();
    server.write_all(forwarded.as_bytes()).unwrap();
    server.write_all(&body).unwrap();
    let _ = std::io::copy(&mut server, &mut client);
}

/// Writes an executable script via a child process so the multi-threaded test process never holds
/// a writable fd to its inode across another thread's `fork()` -> `execve()` window (`ETXTBSY`).
pub fn write_executable(path: &Path, body: &str) {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("cat > \"$1\" && chmod 755 \"$1\"")
        .arg("_")
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "write_executable failed for {}: {status}", path.display());
}
