//! Opening a link outside the application: the page asks, the shell checks and hands the address to the
//! system's opener. A `target="_blank"` link alone does nothing in the desktop webview.

use std::process::{Command, Stdio};

/// Only an `http` or `https` address is one (GC19), the same rule as the page's `isWebAddress`.
/// An address with a control character or a space is refused: it is handed to a program as one argument.
pub fn web_address(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn opener() -> (&'static str, &'static [&'static str]) {
    if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(target_os = "windows") {
        ("explorer", &[])
    } else {
        ("xdg-open", &[])
    }
}

/// Hands `url` to the system's opener, without waiting for it.
pub fn open(url: &str) -> Result<(), String> {
    if !web_address(url) {
        return Err("only an http or https address opens outside the application".to_owned());
    }
    let (program, args) = opener();
    let mut child = Command::new(program)
        .args(args)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("cannot start {program}: {err}"))?;
    // Reap it in the background so it never stays a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    open(&url)
}
