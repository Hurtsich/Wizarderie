//! The HTTP side of the command line: where the server is, who asks, and what it answered.

use crate::text::{pick, tr};
use std::fmt;
use std::io::Write as _;
use std::time::Duration;

use serde_json::Value;
use ureq::config::Config;

use crate::serve;

/// How long a request may take before the server counts as not answering.
const TIMEOUT: Duration = Duration::from_secs(60);
/// What a long poll is given beyond the time the server holds it.
const MARGIN: Duration = Duration::from_secs(30);

/// Why a command did not do what it was asked, with the exit code that says it (plan §13.3).
#[derive(Debug)]
pub enum CliError {
    /// A rule said no: the API's error object.
    Refused {
        status: u16,
        code: String,
        message: String,
    },
    Unreachable(String),
    Usage(String),
    Timeout,
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        match self {
            CliError::Refused { .. } => 1,
            CliError::Usage(_) => 2,
            CliError::Unreachable(_) => 3,
            CliError::Timeout => 4,
        }
    }

    /// A refusal decided on this side of the wire.
    pub(crate) fn refused(message: impl Into<String>) -> CliError {
        CliError::Refused { status: 409, code: "conflict".into(), message: message.into() }
    }

    /// The API's error object, for `--json`.
    pub(crate) fn to_json(&self) -> Value {
        let (status, code) = match self {
            CliError::Refused { status, code, .. } => (*status, code.as_str()),
            CliError::Usage(_) => (400, "invalid"),
            CliError::Unreachable(_) => (503, "unreachable"),
            CliError::Timeout => (408, "timeout"),
        };
        serde_json::json!({"error": {"status": status, "code": code, "message": self.to_string()}})
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::Refused { message, .. } => f.write_str(message),
            CliError::Unreachable(message) | CliError::Usage(message) => f.write_str(message),
            CliError::Timeout => f.write_str(pick("timed out", "délai dépassé")),
        }
    }
}

impl std::error::Error for CliError {}

pub struct Client {
    url: String,
    token: String,
}

impl Client {
    /// The server's address, with no slash at its end.
    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    /// `url`, else `WZDR_URL`, else the port of `server.json`; `WZDR_TOKEN`, else the user's file.
    pub fn from_env(url: Option<&str>) -> Result<Client, CliError> {
        let set = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let url = match url.map(str::to_owned).or_else(|| set("WZDR_URL")) {
            Some(url) => url,
            None => {
                let port = serve::server_info().map(|info| info.port).ok_or_else(no_server)?;
                format!("http://127.0.0.1:{port}")
            }
        };
        let token = match set("WZDR_TOKEN") {
            Some(token) => token,
            None => {
                let path = serve::home().join("token");
                std::fs::read_to_string(&path).map_err(|e| {
                    CliError::Unreachable(tr!(
                        "no token: set `WZDR_TOKEN`, or start the server once ({}: {e})",
                        "pas de jeton : posez `WZDR_TOKEN`, ou démarrez le serveur une fois ({} : {e})",
                        path.display()
                    ))
                })?
            }
        };
        Ok(Client { url: url.trim_end_matches('/').to_owned(), token: token.trim().to_owned() })
    }

    pub fn get(&self, path: &str) -> Result<Value, CliError> {
        parsed(&self.get_raw(path)?)
    }

    /// The body as it was received.
    pub(crate) fn get_raw(&self, path: &str) -> Result<String, CliError> {
        let (_, body) = self.request("GET", path, None, TIMEOUT)?;
        Ok(body)
    }

    pub fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, CliError> {
        parsed(&self.send_raw(method, path, body)?)
    }

    pub(crate) fn send_raw(
        &self,
        method: &str,
        path: &str,
        body: &Value,
    ) -> Result<String, CliError> {
        let (_, body) = self.request(method, path, Some(body), TIMEOUT)?;
        Ok(body)
    }

    /// A long poll of `timeout_secs`; `None` when the server answers 204.
    // `wzdr wait` takes the body as received, to print it: this is the parsed reading of it.
    #[allow(dead_code)]
    pub fn get_until(&self, path: &str, timeout_secs: u64) -> Result<Option<Value>, CliError> {
        self.get_until_raw(path, timeout_secs)?.map(|body| parsed(&body)).transpose()
    }

    pub(crate) fn get_until_raw(
        &self,
        path: &str,
        timeout_secs: u64,
    ) -> Result<Option<String>, CliError> {
        let patience = Duration::from_secs(timeout_secs).saturating_add(MARGIN);
        let (status, body) = self.request("GET", path, None, patience)?;
        Ok((status != 204).then_some(body))
    }

    /// A client with its own patience, for what must not hold its caller.
    pub(crate) fn within(
        &self,
        path: &str,
        body: Option<&Value>,
        patience: Duration,
    ) -> Result<Value, CliError> {
        let method = if body.is_some() { "POST" } else { "GET" };
        let (_, body) = self.request(method, path, body, patience)?;
        parsed(&body)
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        patience: Duration,
    ) -> Result<(u16, String), CliError> {
        let url = format!("{}{path}", self.url);
        let bearer = format!("Bearer {}", self.token);
        // Agents ask for no language and read English; a person sets `WZDR_LANG=fr`.
        let language = std::env::var("WZDR_LANG").unwrap_or_else(|_| "en".into());
        // The server is on this machine: no proxy of the environment stands between.
        let agent = Config::builder()
            .http_status_as_error(false)
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(patience))
            .build()
            .new_agent();
        let unreachable = |e: ureq::Error| match e {
            ureq::Error::Timeout(_) => CliError::Unreachable(tr!(
                "the server at {} did not answer in time",
                "le serveur à {} n'a pas répondu à temps",
                self.url
            )),
            other => CliError::Unreachable(tr!(
                "no server answers at {}: {other}",
                "aucun serveur ne répond à {} : {other}",
                self.url
            )),
        };
        let sent = match (method, body) {
            ("GET", _) => agent
                .get(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .call(),
            ("DELETE", _) => agent
                .delete(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .call(),
            ("POST", Some(body)) => agent
                .post(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .send_json(body),
            ("POST", None) => agent
                .post(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .send_empty(),
            ("PUT", Some(body)) => agent
                .put(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .send_json(body),
            ("PATCH", Some(body)) => agent
                .patch(&url)
                .header("Authorization", &bearer)
                .header("Accept-Language", &language)
                .send_json(body),
            _ => {
                return Err(CliError::Usage(tr!(
                    "`{method}` is not a method of the API",
                    "`{method}` n'est pas une méthode de l'API"
                )));
            }
        };
        let mut response = sent.map_err(unreachable)?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(u64::MAX)
            .read_to_string()
            .map_err(unreachable)?;
        if status >= 400 {
            return Err(refusal(status, &text));
        }
        Ok((status, text))
    }
}

fn no_server() -> CliError {
    CliError::Unreachable(tr!(
        "no server is running: start one with `wzdr serve --detach`",
        "aucun serveur ne tourne : démarrez-en un avec `wzdr serve --detach`"
    ))
}

fn refusal(status: u16, body: &str) -> CliError {
    let error = serde_json::from_str::<Value>(body).unwrap_or_default();
    let error = &error["error"];
    CliError::Refused {
        status,
        code: error["code"].as_str().unwrap_or("error").to_owned(),
        message: error["message"].as_str().map_or_else(
            || tr!("the server answered {status}", "le serveur a répondu {status}"),
            str::to_owned,
        ),
    }
}

fn parsed(body: &str) -> Result<Value, CliError> {
    if body.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(body).map_err(not_json)
}

/// What is said of an answer of the server that cannot be read.
pub(crate) fn not_json(error: serde_json::Error) -> CliError {
    CliError::Unreachable(tr!(
        "the server's answer is not JSON: {error}",
        "la réponse du serveur n'est pas du JSON : {error}"
    ))
}

/// How a command prints: lines for a human, or the JSON document alone.
pub struct Out {
    pub json: bool,
}

impl Out {
    pub fn show(&self, value: &Value, human: &dyn Fn(&Value) -> String) {
        if self.json {
            self.line(&value.to_string());
        } else {
            self.line(&human(value));
        }
    }

    /// A body printed as it was received.
    pub(crate) fn body(
        &self,
        body: &str,
        human: &dyn Fn(&Value) -> String,
    ) -> Result<(), CliError> {
        if self.json {
            self.line(body.trim_end());
        } else {
            self.line(&human(&parsed(body)?));
        }
        Ok(())
    }

    /// One block on stdout. A reader that left, as `| head` does, is not an error.
    pub(crate) fn line(&self, text: &str) {
        if !text.is_empty() {
            let _ = writeln!(std::io::stdout(), "{}", text.trim_end_matches('\n'));
        }
    }
}
