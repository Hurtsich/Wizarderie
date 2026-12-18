//! The skills and prompts embedded in the binary, and their installation under `<home>/skills`
//! (plan §6.5). An upgrade never overwrites a text the user edited, and never leaves an old one
//! silently in place.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wzdr_core::error::Error;
use wzdr_core::model::{Duty, Role};

#[derive(RustEmbed)]
#[folder = "../../skills"]
struct Embedded;

const MANIFEST: &str = "manifest.json";

/// The largest `SKILL.md` an embedded skill may be (plan I3 §5, measured: the largest is 3 873).
pub const MAX_SKILL_BYTES: usize = 8_000;
/// What the `read: always` skills of one duty may add up to: what a run reads before it starts.
pub const MAX_ALWAYS_BYTES: usize = 12_000;

/// What a start changed under `<home>/skills`, as paths relative to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SyncReport {
    pub written: Vec<String>,
    pub replaced: Vec<String>,
    /// Edited by the user and left alone: the new text is beside it, as `SKILL.md.new`.
    pub kept: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Manifest {
    tool_version: String,
    /// The text this tool last offered for each path, as its SHA-256.
    files: BTreeMap<String, String>,
}

/// The built-in role's prompt, `skills/roles/<name>.md`.
pub fn role_prompt(name: &str) -> Option<&'static str> {
    match name {
        "worker" => Some(include_str!("../../../skills/roles/worker.md")),
        "researcher" => Some(include_str!("../../../skills/roles/researcher.md")),
        "qc" => Some(include_str!("../../../skills/roles/qc.md")),
        _ => None,
    }
}

pub fn lead_prompt() -> &'static str {
    include_str!("../../../skills/lead/PROMPT.md")
}

/// The embedded `<name>/SKILL.md` files; the prompts and the read-me beside them are not skills.
fn embedded() -> impl Iterator<Item = std::borrow::Cow<'static, str>> {
    Embedded::iter().filter(|path| path.ends_with("/SKILL.md") && path.split('/').count() == 2)
}

/// Installs the embedded skills of version `tool_version` under `<home>/skills`.
pub fn sync(home: &Path, tool_version: &str) -> Result<SyncReport, Error> {
    let files = embedded()
        .filter_map(|path| Some((path.to_string(), Embedded::get(&path)?.data.into_owned())))
        .collect::<Vec<_>>();
    install(&home.join("skills"), tool_version, &files)
}

fn install(
    dir: &Path,
    tool_version: &str,
    files: &[(String, Vec<u8>)],
) -> Result<SyncReport, Error> {
    let manifest_path = dir.join(MANIFEST);
    let mut manifest: Manifest = match read(&manifest_path)? {
        // A manifest that cannot be read says nothing: every differing file counts as edited.
        Some(text) => serde_json::from_slice(&text).unwrap_or_default(),
        None => Manifest::default(),
    };
    let mut report = SyncReport::default();
    for (name, new) in files {
        let path = dir.join(name);
        let offered = digest(new);
        match read(&path)? {
            None => {
                write(&path, new)?;
                report.written.push(name.clone());
            }
            Some(old) if old == *new => {}
            Some(old) => {
                let known = manifest.files.get(name);
                if known == Some(&digest(&old)) {
                    write(&path, new)?;
                    report.replaced.push(name.clone());
                } else if known != Some(&offered) {
                    write(&path.with_extension("md.new"), new)?;
                    report.kept.push(name.clone());
                }
                // Else: edited, and this version offers nothing it had not offered already.
            }
        }
        manifest.files.insert(name.clone(), offered);
    }
    tool_version.clone_into(&mut manifest.tool_version);
    let text = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| Error::Internal(format!("the manifest of the skills: {e}")))?;
    write(&manifest_path, &text)?;
    Ok(report)
}

/// A skill as the prompt of a run needs it, from the front-matter of its `SKILL.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skill {
    pub name: String,
    pub read: String,
    /// `work`, `review` or `any`.
    pub duty: String,
    pub text: Vec<u8>,
}

/// A skill as `wzdr skills` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillInfo {
    pub name: String,
    /// `work`, `review` or `any`.
    pub duty: String,
    /// `always` or `when <case>`.
    pub read: String,
    pub bytes: usize,
    /// The installed text is not the one this version of the tool offers.
    pub edited: bool,
    /// A newer text waits beside it, as `SKILL.md.new`.
    pub newer: bool,
}

/// Every installed skill, by name.
pub fn listing(home: &Path) -> Result<Vec<SkillInfo>, Error> {
    let dir = home.join("skills");
    // A home no server has started in has no skills folder yet: an empty list, not an error.
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut infos = Vec::new();
    for skill in installed(home)? {
        let offered = Embedded::get(&format!("{}/SKILL.md", skill.name));
        // A skill of the user's own, that this version does not offer, is not an edited one.
        let edited = offered.is_some_and(|file| file.data.as_ref() != skill.text.as_slice());
        let newer = dir.join(&skill.name).join("SKILL.md.new").is_file();
        infos.push(SkillInfo {
            bytes: skill.text.len(),
            name: skill.name,
            duty: skill.duty,
            read: skill.read,
            edited,
            newer,
        });
    }
    Ok(infos)
}

/// The skills a run of `role` is told: those of its duty, and only the ones it names when it names any.
pub(crate) fn selected(home: &Path, role: &Role) -> Result<Vec<Skill>, Error> {
    let duty = match role.duty {
        Duty::Work => "work",
        Duty::Review => "review",
    };
    let wanted = |skill: &Skill| {
        (role.skills.is_empty() || role.skills.contains(&skill.name))
            && (skill.duty == duty || skill.duty == "any")
    };
    Ok(installed(home)?.into_iter().filter(wanted).collect())
}

/// The skills a run of `role` is told, as `wzdr skills` lists them.
pub fn for_role(home: &Path, role: &Role) -> Result<Vec<SkillInfo>, Error> {
    let names: Vec<String> = selected(home, role)?.into_iter().map(|skill| skill.name).collect();
    Ok(listing(home)?.into_iter().filter(|info| names.contains(&info.name)).collect())
}

/// What is over a size the tool holds, one sentence each; empty when nothing is.
pub fn oversize(skills: &[SkillInfo]) -> Vec<String> {
    let mut lines: Vec<String> = skills
        .iter()
        .filter(|skill| skill.bytes > MAX_SKILL_BYTES)
        .map(|skill| {
            format!(
                "`{}` is {} bytes, over the {MAX_SKILL_BYTES} a skill may be",
                skill.name, skill.bytes
            )
        })
        .collect();
    for duty in ["work", "review"] {
        let always: usize = skills
            .iter()
            .filter(|skill| skill.read == "always" && (skill.duty == duty || skill.duty == "any"))
            .map(|skill| skill.bytes)
            .sum();
        if always > MAX_ALWAYS_BYTES {
            lines.push(format!(
                "the skills read at the start of a {duty} run add up to {always} bytes, over the \
                 {MAX_ALWAYS_BYTES} they may"
            ));
        }
    }
    lines
}

/// The skills installed under `<home>/skills` — the user's edits included — by name.
pub(crate) fn installed(home: &Path) -> Result<Vec<Skill>, Error> {
    let dir = home.join("skills");
    let entries = fs::read_dir(&dir).map_err(|e| io("read", &dir, &e))?;
    let mut skills = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io("read", &dir, &e))?;
        let Some(text) = read(&entry.path().join("SKILL.md"))? else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        let front = front_matter(&String::from_utf8_lossy(&text));
        // A file whose front-matter the user broke is still a skill of every duty.
        let read = front.get("read").cloned().unwrap_or_else(|| "always".to_owned());
        let duty = front.get("duty").cloned().unwrap_or_else(|| "any".to_owned());
        skills.push(Skill { name, read, duty, text });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

fn front_matter(text: &str) -> BTreeMap<String, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return BTreeMap::new();
    }
    lines
        .take_while(|line| line.trim_end() != "---")
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect()
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(io("read", path, &e)),
    }
}

fn write(path: &Path, content: &[u8]) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io("create", parent, &e))?;
    }
    fs::write(path, content).map_err(|e| io("write", path, &e))
}

fn io(what: &str, path: &Path, error: &std::io::Error) -> Error {
    Error::Internal(format!("cannot {what} {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_skill_has_its_four_keys() {
        let names: Vec<String> = embedded().map(|p| p.to_string()).collect();
        assert!(names.len() >= 4, "{names:?}");
        for path in names {
            let file = Embedded::get(&path).unwrap();
            let front = front_matter(&String::from_utf8_lossy(&file.data));
            let name = path.trim_end_matches("/SKILL.md");
            assert_eq!(front.get("name").map(String::as_str), Some(name), "{path}");
            assert!(front.contains_key("description"), "{path}");
            let read = &front["read"];
            assert!(read == "always" || read.starts_with("when "), "{path}: {read}");
            assert!(["work", "review", "any"].contains(&front["duty"].as_str()), "{path}");
        }
    }

    fn sync_into(home: &Path) {
        sync(home, "test").unwrap();
    }

    #[test]
    fn t01_the_embedded_set_holds_its_sizes() {
        let home = tempfile::tempdir().unwrap();
        sync_into(home.path());
        let skills = listing(home.path()).unwrap();
        assert!(skills.len() >= 4, "{skills:?}");
        assert_eq!(oversize(&skills), Vec::<String>::new());
        // The duties' sums are those of the whole set, not of one skill.
        for duty in ["work", "review"] {
            let always: usize = skills
                .iter()
                .filter(|s| s.read == "always" && (s.duty == duty || s.duty == "any"))
                .map(|s| s.bytes)
                .sum();
            assert!(always <= MAX_ALWAYS_BYTES, "{duty}: {always}");
        }
        assert!(skills.iter().all(|s| s.bytes <= MAX_SKILL_BYTES));
    }

    #[test]
    fn t01_a_skill_over_a_size_is_named() {
        let at = |name: &str, duty: &str, bytes| SkillInfo {
            name: name.to_owned(),
            duty: duty.to_owned(),
            read: "always".to_owned(),
            bytes,
            edited: false,
            newer: false,
        };
        let big = at("big", "work", MAX_SKILL_BYTES + 1);
        assert!(oversize(&[big])[0].contains("`big`"));
        // Three skills each within a skill's size, over the duty's together.
        let each = MAX_ALWAYS_BYTES / 2 + 1;
        let lines = oversize(&[at("a", "work", each), at("b", "any", each)]);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("work run"), "{lines:?}");
        assert!(oversize(&[at("a", "work", each), at("b", "review", each)]).is_empty());
    }

    #[test]
    fn t02_a_home_no_server_started_in_lists_no_skill() {
        let home = tempfile::tempdir().unwrap();
        assert!(listing(home.path()).unwrap().is_empty());
    }

    #[test]
    fn t02_edited_and_newer_are_each_their_own() {
        let home = tempfile::tempdir().unwrap();
        sync_into(home.path());
        let dir = home.path().join("skills");
        let plain = listing(home.path()).unwrap();
        assert!(plain.iter().all(|s| !s.edited && !s.newer), "{plain:?}");

        let mut mine = fs::read_to_string(dir.join("board/SKILL.md")).unwrap();
        mine.push_str("\nMine.\n");
        fs::write(dir.join("board/SKILL.md"), &mine).unwrap();
        fs::write(dir.join("asking/SKILL.md.new"), "a newer text").unwrap();
        // A skill of the user's own is not an edited one.
        fs::create_dir_all(dir.join("mine")).unwrap();
        fs::write(dir.join("mine/SKILL.md"), "---\nname: mine\n---\n").unwrap();

        let by = |name: &str| {
            let list = listing(home.path()).unwrap();
            list.into_iter().find(|s| s.name == name).unwrap()
        };
        let board = by("board");
        assert_eq!((board.edited, board.newer, board.bytes), (true, false, mine.len()));
        let asking = by("asking");
        assert_eq!((asking.edited, asking.newer), (false, true));
        let own = by("mine");
        assert_eq!((own.edited, own.newer, own.duty.as_str()), (false, false, "any"));
    }

    #[test]
    fn a_new_version_replaces_only_what_the_user_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let files = |a: &str, b: &str| {
            vec![
                ("a/SKILL.md".to_owned(), a.as_bytes().to_vec()),
                ("b/SKILL.md".to_owned(), b.as_bytes().to_vec()),
            ]
        };
        install(dir.path(), "1", &files("a1", "b1")).unwrap();
        fs::write(dir.path().join("b/SKILL.md"), "mine").unwrap();

        let report = install(dir.path(), "2", &files("a2", "b2")).unwrap();
        assert_eq!(report.replaced, ["a/SKILL.md"]);
        assert_eq!(report.kept, ["b/SKILL.md"]);
        assert_eq!(fs::read_to_string(dir.path().join("a/SKILL.md")).unwrap(), "a2");
        assert_eq!(fs::read_to_string(dir.path().join("b/SKILL.md")).unwrap(), "mine");
        assert_eq!(fs::read_to_string(dir.path().join("b/SKILL.md.new")).unwrap(), "b2");

        // The same version again tells nothing; the next one tells again.
        assert_eq!(install(dir.path(), "2", &files("a2", "b2")).unwrap(), SyncReport::default());
        let report = install(dir.path(), "3", &files("a2", "b3")).unwrap();
        assert_eq!(report.kept, ["b/SKILL.md"]);
        assert_eq!(fs::read_to_string(dir.path().join("b/SKILL.md.new")).unwrap(), "b3");
    }
}
