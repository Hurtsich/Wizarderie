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
