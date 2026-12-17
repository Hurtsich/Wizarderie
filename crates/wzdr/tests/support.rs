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
const PATH: &str = "/usr/local/bin:/usr/bin:/bin";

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
    /// A home and a repository with one commit; no server.
    pub fn bare() -> Rig {
        // Not under `/tmp`: a sandbox mounts the run's own folder there.
        let dir = tempfile::Builder::new()
            .prefix("wzdr-")
            .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
            .unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (home, repo) = (root.join("home"), root.join("repo"));
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(root.join("user")).unwrap();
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
