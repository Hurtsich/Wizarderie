//! `wzdr-git` is the only crate that runs `git` (`docs/architecture.md`, « Git »): a source that
//! spawns it elsewhere turns this red.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// The fake harness plays an agent, inside the sandbox: it commits as an agent does.
const AN_AGENT: &str = "wzdr/src/fake.rs";

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_other_crate_spawns_git() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = Vec::new();
    for entry in fs::read_dir(crates).unwrap() {
        let folder = entry.unwrap().path();
        if !folder.ends_with("wzdr-git") && folder.join("src").is_dir() {
            sources(&folder.join("src"), &mut found);
        }
    }
    assert!(found.len() > 20, "the sources were not found under {}", crates.display());
    let spawns: Vec<&PathBuf> = found
        .iter()
        .filter(|path| !path.ends_with(AN_AGENT))
        .filter(|path| fs::read_to_string(path).unwrap().contains("Command::new(\"git\")"))
        .collect();
    assert!(spawns.is_empty(), "git is run outside wzdr-git: {spawns:?}");
}
