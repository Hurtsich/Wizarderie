//! Test 14: `docs/cli.md` names every command and flag of `wzdr --help`, and no other.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// Said once for every command, or clap's own.
const GLOBAL: [&str; 4] = ["--json", "--url", "--help", "--version"];

/// A command's flags: each way of writing one, and the long name it stands for.
type Flags = BTreeMap<String, String>;

/// Walks `--help` from `path`, noting each command that has no sub-command.
fn walk(path: &[String], leaves: &mut BTreeMap<String, Flags>) {
    let out = Command::new(env!("CARGO_BIN_EXE_wzdr")).args(path).arg("--help").output().unwrap();
    assert!(out.status.success(), "{path:?}");
    let help = String::from_utf8(out.stdout).unwrap();
    let section = |title: &str| {
        let after = help.split_once(&format!("\n{title}:\n")).map_or("", |(_, after)| after);
        let lines: Vec<&str> =
            after.lines().take_while(|l| l.is_empty() || l.starts_with(' ')).collect();
        lines
    };
    let commands: Vec<&str> = section("Commands")
        .iter()
        // A name sits two spaces in; what is further right goes on a description.
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    if !commands.is_empty() {
        for name in commands {
            let mut path = path.to_vec();
            path.push(name.to_owned());
            walk(&path, leaves);
        }
        return;
    }
    let mut flags = Flags::new();
    for line in section("Options") {
        let line = line.trim_start();
        if !line.starts_with('-') {
            continue;
        }
        let words: Vec<&str> = line
            .split_whitespace()
            .take_while(|word| word.starts_with('-') || word.starts_with('<'))
            .map(|word| word.trim_end_matches(','))
            .filter(|word| word.starts_with('-'))
            .collect();
        let long = words.iter().find(|w| w.starts_with("--")).copied().unwrap_or(words[0]);
        if !GLOBAL.contains(&long) {
            flags.extend(words.iter().map(|w| ((*w).to_owned(), long.to_owned())));
        }
    }
    leaves.insert(path.join(" "), flags);
}

/// The words between a pair of backticks that start with `wzdr `.
fn spans(page: &str) -> Vec<&str> {
    page.lines()
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .filter(|span| span.starts_with("wzdr "))
        .collect()
}

#[test]
fn t14_the_page_names_every_command_and_flag_and_no_other() {
    let mut leaves = BTreeMap::new();
    walk(&[], &mut leaves);
    assert!(leaves.len() > 30, "{:?}", leaves.keys());
    assert!(!leaves.contains_key("fake-agent"), "the fake agent is hidden");

    let page =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/cli.md")).unwrap();
    let mut named: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for span in spans(&page) {
        let words: Vec<&str> = span
            .split_whitespace()
            .skip(1)
            .map(|word| word.trim_matches(['[', ']', '…']))
            .collect();
        // The line that gives the shape of every command.
        if words.last() == Some(&"<command>") {
            continue;
        }
        // The command is the longest run of first words that is one.
        let found =
            (1..=words.len()).rev().find_map(|n| leaves.get_key_value(&words[..n].join(" ")));
        let Some((command, flags)) = found else { panic!("`{span}` names no command") };
        let named = named.entry(command.as_str()).or_default();
        for word in &words[command.split(' ').count()..] {
            if word.starts_with('-') {
                let long = flags.get(*word);
                let long = long.unwrap_or_else(|| panic!("`{span}`: no flag `{word}`"));
                named.insert(long.clone());
            }
        }
    }
    for (command, flags) in &leaves {
        let named = named.get(command.as_str());
        let named = named.unwrap_or_else(|| panic!("`wzdr {command}` is not in the page"));
        let wanted: BTreeSet<String> = flags.values().cloned().collect();
        assert_eq!(named, &wanted, "the flags of `wzdr {command}`");
    }
    // And no flag anywhere in the page that no command has.
    let known: BTreeSet<&str> =
        leaves.values().flat_map(|f| f.keys().map(String::as_str)).chain(GLOBAL).collect();
    for word in page.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        if word.starts_with("--") && word.chars().any(|c| c.is_ascii_alphabetic()) {
            assert!(known.contains(word), "`{word}` is a flag of no command");
        }
    }
}

/// The window of `tauri dev` is served from an origin an installed server refuses
/// (`docs/decisions/2026-12-11-strict-cors.md`): what a user reads never gives that command. It is in
/// `CONTRIBUTING.md`, for whoever works on the application, with the server it needs.
#[test]
fn no_page_a_user_reads_gives_the_development_command() {
    fn files(at: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        if at.is_file() {
            found.push(at.to_owned());
            return;
        }
        for entry in std::fs::read_dir(at).unwrap() {
            files(&entry.unwrap().path(), found);
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut read = Vec::new();
    for at in ["README.md", "README.fr.md", "docs/guide", "docs/macos.md", "app/src/i18n", "skills"]
    {
        files(&root.join(at), &mut read);
    }
    assert!(read.len() > 20, "{read:?}");
    for path in read {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(!text.contains("tauri dev"), "{} gives `tauri dev`", path.display());
    }
    // What the pages give instead exists.
    let makefile = std::fs::read_to_string(root.join("Makefile")).unwrap();
    assert!(makefile.contains("\napp: "), "no `make app`");
    for page in [
        "README.md",
        "README.fr.md",
        "docs/guide/en/first-steps.md",
        "docs/guide/fr/first-steps.md",
    ] {
        let text = std::fs::read_to_string(root.join(page)).unwrap();
        assert!(text.contains("make app") && text.contains("wzdr-app"), "{page}");
    }
    let contributing = std::fs::read_to_string(root.join("CONTRIBUTING.md")).unwrap();
    assert!(contributing.contains("cargo build -p wzdr") && contributing.contains("tauri dev"));
}
