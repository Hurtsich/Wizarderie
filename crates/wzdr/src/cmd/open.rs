//! `wzdr open`: the board in the browser, signed in, with no token in any address.
//!
//! The server gives a code that is good once and for two minutes; the page exchanges it for a session
//! and never holds the token. The address shown carries neither, and the one handed to the browser
//! carries the code alone.

use crate::text::tr;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Context, field};
use crate::client::CliError;

pub fn run(context: &Context) -> Result<(), CliError> {
    let signed = sign_in(context)?;
    if context.out.json {
        context.out.show(&signed.json(), &|_| String::new());
        return Ok(());
    }
    let opened = opener().map(|opener| launch(&opener, &signed.address()));
    let _ = writeln!(std::io::stdout(), "{}", signed.words(opened.as_ref()));
    Ok(())
}

/// A page and the code that signs it in.
pub(super) struct Signed {
    page: String,
    code: String,
}

impl Signed {
    /// What the browser is given: the code, never the token.
    pub(super) fn address(&self) -> String {
        format!("{}#code={}", self.page, self.code)
    }

    fn json(&self) -> Value {
        json!({"page": self.page, "code": self.code})
    }

    /// What the user is told, whether a browser was started (`Some`) or there is none here.
    pub(super) fn words(&self, opened: Option<&Result<(), String>>) -> String {
        let page = &self.page;
        let (first, second) = self.code.split_at(self.code.len() / 2);
        let typed = format!("{first}-{second}");
        match opened {
            Some(Ok(())) => tr!(
                "Opening the board in your browser, signed in. If nothing opens: go to {page} and \
                 enter the code {typed} (good once, for two minutes).",
                "Le tableau s'ouvre dans votre navigateur, déjà connecté. Si rien ne s'ouvre : allez \
                 sur {page} et saisissez le code {typed} (valable une fois, deux minutes)."
            ),
            Some(Err(error)) => tr!(
                "The browser did not open ({error}). Go to {page} and enter the code {typed} (good \
                 once, for two minutes).",
                "Le navigateur ne s'est pas ouvert ({error}). Allez sur {page} et saisissez le code \
                 {typed} (valable une fois, deux minutes)."
            ),
            None => tr!(
                "Open {page} in your browser and enter the code {typed} (good once, for two minutes).",
                "Ouvrez {page} dans votre navigateur et saisissez le code {typed} (valable une fois, \
                 deux minutes)."
            ),
        }
    }
}

pub(super) fn sign_in(context: &Context) -> Result<Signed, CliError> {
    let client = context.client()?;
    let answer = client.send("POST", "/api/session/codes", &json!({}))?;
    Ok(Signed { page: format!("{}/", client.url()), code: field(&answer, "code") })
}

/// The program that opens an address in the user's browser: `$BROWSER`, else the desktop's own — and
/// only where a desktop is (a session with no display has none to open).
pub(super) fn opener() -> Option<PathBuf> {
    if let Some(browser) = std::env::var_os("BROWSER").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(browser));
    }
    let (name, display) = if cfg!(target_os = "macos") {
        ("open", true)
    } else {
        let shown = ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
        ("xdg-open", shown)
    };
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).map(|dir| dir.join(name)).find(|file| file.is_file());
    found.filter(|_| display)
}

/// The opener, started away from this terminal: it is not waited for.
pub(super) fn launch(opener: &Path, address: &str) -> Result<(), String> {
    let mut child = std::process::Command::new(opener)
        .arg(address)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
