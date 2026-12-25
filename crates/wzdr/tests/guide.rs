//! GC35: the guide's two languages hold the same pages, headings, and code blocks; every
//! `wzdr ` command exists; every relative doc link resolves; sizes stay within `MAX_GUIDE_BYTES`;
//! and no raw HTML or image appears.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use wzdr_core::config::{
    Config, ForgeConfig, HarnessConfig, LeadConfig, MountConfig, SandboxConfig, ServerConfig,
};
use wzdr_core::model::Settings;

const MAX_GUIDE_BYTES: usize = 16_000;
const GLOBAL: [&str; 4] = ["--json", "--url", "--help", "--version"];

type Flags = BTreeMap<String, String>;

fn docs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wzdr-guide-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn slug(heading: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in heading.chars().filter(|c| !matches!(c, '\'' | '’')) {
        let folded = match ch {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'œ' | 'Œ' => 'o',
            c => c.to_ascii_lowercase(),
        };
        if folded.is_ascii_alphanumeric() {
            out.push(folded);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn walk_cli(path: &[String], leaves: &mut BTreeMap<String, Flags>) {
    let out = Command::new(env!("CARGO_BIN_EXE_wzdr")).args(path).arg("--help").output().unwrap();
    assert!(out.status.success(), "{path:?}");
    let help = String::from_utf8(out.stdout).unwrap();
    let section = |title: &str| {
        let after = help.split_once(&format!("\n{title}:\n")).map_or("", |(_, after)| after);
        after.lines().take_while(|l| l.is_empty() || l.starts_with(' ')).collect::<Vec<_>>()
    };
    let commands: Vec<&str> = section("Commands")
        .iter()
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    if !commands.is_empty() {
        for name in commands {
            let mut path = path.to_vec();
            path.push(name.to_owned());
            walk_cli(&path, leaves);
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

fn list_md_files(dir: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    if !dir.exists() {
        return files;
    }
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
            files.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    files
}

fn check_same_pages(guide_dir: &Path) -> Result<Vec<String>, String> {
    let en = list_md_files(&guide_dir.join("en"));
    let fr = list_md_files(&guide_dir.join("fr"));
    if en != fr {
        return Err(format!("guide pages differ: en={en:?}, fr={fr:?}"));
    }
    if en.is_empty() {
        return Err("no guide pages found".to_owned());
    }
    Ok(en.into_iter().collect())
}

fn parse_structure(markdown: &str) -> ([usize; 6], Vec<String>, BTreeSet<String>) {
    let mut levels = [0usize; 6];
    let mut blocks = Vec::new();
    let mut anchors = BTreeSet::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut in_fence = false;
    let mut fence_buf = String::new();

    for raw in markdown.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            if in_fence {
                blocks.push(std::mem::take(&mut fence_buf));
                in_fence = false;
            } else {
                in_fence = true;
            }
            continue;
        }
        if in_fence {
            fence_buf.push_str(raw);
            fence_buf.push('\n');
            continue;
        }

        let hashes = raw.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && raw.as_bytes().get(hashes) == Some(&b' ') {
            levels[hashes - 1] += 1;
            let text = raw[hashes + 1..].trim();
            let base = {
                let s = slug(text);
                if s.is_empty() { "section".to_owned() } else { s }
            };
            let count = seen.get(&base).copied().unwrap_or(0);
            seen.insert(base.clone(), count + 1);
            let id = if count == 0 { base } else { format!("{base}-{count}") };
            anchors.insert(id);
        }
    }

    (levels, blocks, anchors)
}

fn check_headings_and_code_blocks(en: &str, fr: &str) -> Result<(), String> {
    let (en_levels, en_blocks, _) = parse_structure(en);
    let (fr_levels, fr_blocks, _) = parse_structure(fr);
    if en_levels != fr_levels {
        return Err(format!("heading counts differ: en={en_levels:?}, fr={fr_levels:?}"));
    }
    if en_blocks != fr_blocks {
        return Err(format!("code blocks differ: en={en_blocks:?}, fr={fr_blocks:?}"));
    }
    Ok(())
}

fn check_wzdr_commands(markdown: &str, leaves: &BTreeMap<String, Flags>) -> Result<(), String> {
    let mut candidates: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            if trimmed.starts_with("wzdr ") {
                candidates.push(trimmed.to_owned());
            }
        } else {
            for span in line.split('`').skip(1).step_by(2) {
                if span.starts_with("wzdr ") {
                    candidates.push(span.to_owned());
                }
            }
        }
    }

    for span in candidates {
        let words: Vec<&str> = span
            .split_whitespace()
            .skip(1)
            .map(|w| w.trim_matches(['[', ']', '…']))
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() || words.last() == Some(&"<command>") {
            continue;
        }
        let found =
            (1..=words.len()).rev().find_map(|n| leaves.get_key_value(&words[..n].join(" ")));
        let Some((command, flags)) = found else {
            return Err(format!("`{span}` names no command"));
        };
        for word in &words[command.split(' ').count()..] {
            if word.starts_with('-') && !GLOBAL.contains(word) && !flags.contains_key(*word) {
                return Err(format!("`{span}`: no flag `{word}`"));
            }
        }
    }
    Ok(())
}

fn check_links(page_path: &Path, markdown: &str, docs_root: &Path) -> Result<(), String> {
    let (_, _, own_anchors) = parse_structure(markdown);
    let mut in_fence = false;

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'['
                && (i == 0 || bytes[i - 1] != b'!')
                && let Some(close_bracket) = line[i + 1..].find("](")
                && let Some(close_paren) = line[i + 1 + close_bracket + 2..].find(')')
            {
                let after_open = i + 1 + close_bracket + 2;
                let target = line[after_open..after_open + close_paren].trim();
                i = after_open + close_paren + 1;

                if target.is_empty()
                    || target.starts_with("http://")
                    || target.starts_with("https://")
                    || target.starts_with("mailto:")
                {
                    continue;
                }
                if let Some(anchor) = target.strip_prefix('#') {
                    if !own_anchors.contains(anchor) {
                        return Err(format!(
                            "missing anchor `#{anchor}` in {}",
                            page_path.display()
                        ));
                    }
                    continue;
                }
                let (raw_path, anchor) = match target.split_once('#') {
                    Some((p, a)) => (p, Some(a)),
                    None => (target, None),
                };
                if !raw_path.ends_with(".md") {
                    continue;
                }
                let resolved = if let Some(rel) =
                    raw_path.strip_prefix("/docs/").or_else(|| raw_path.strip_prefix("docs/"))
                {
                    docs_root.join(rel)
                } else {
                    page_path.parent().unwrap().join(raw_path)
                };
                if !resolved.is_file() {
                    return Err(format!("missing target `{target}` from {}", page_path.display()));
                }
                if let Some(anchor) = anchor {
                    let target_md = fs::read_to_string(&resolved).unwrap();
                    let (_, _, target_anchors) = parse_structure(&target_md);
                    if !target_anchors.contains(anchor) {
                        return Err(format!(
                            "missing anchor `#{anchor}` in target `{}`",
                            resolved.display()
                        ));
                    }
                }
                continue;
            }
            i += 1;
        }
    }
    Ok(())
}

fn check_size(page_path: &Path, markdown: &str) -> Result<(), String> {
    if markdown.len() > MAX_GUIDE_BYTES {
        return Err(format!(
            "{} is {} bytes (max {MAX_GUIDE_BYTES})",
            page_path.display(),
            markdown.len()
        ));
    }
    Ok(())
}

/// `![words](../../html/images/<en|fr>/<name>.webp)`, alone on its line.
fn is_guide_picture(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("![").and_then(|rest| rest.strip_suffix(".webp)")) else {
        return false;
    };
    let Some((words, path)) = rest.split_once("](../../html/images/") else {
        return false;
    };
    let Some((language, name)) = path.split_once('/') else {
        return false;
    };
    !words.is_empty()
        && !words.contains(['[', ']', '<'])
        && ["en", "fr"].contains(&language)
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

fn check_no_html_or_images(markdown: &str) -> Result<(), String> {
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        // Strip inline code spans before checking for images or raw HTML tags.
        let outside_code: String = line.split('`').step_by(2).collect::<Vec<_>>().join(" ");

        // The one picture a page may show is a line of its own, a committed picture of the application.
        if outside_code.contains("![") {
            if !is_guide_picture(line) {
                return Err(format!("image found in line: {line}"));
            }
            continue;
        }

        let bytes = outside_code.as_bytes();
        for i in 0..bytes.len() {
            if bytes[i] == b'<'
                && let Some(&next) = bytes.get(i + 1)
                && (next.is_ascii_alphabetic() || next == b'/')
                && outside_code[i + 1..].contains('>')
            {
                return Err(format!("raw HTML tag found in line: {line}"));
            }
        }
    }
    Ok(())
}

#[test]
fn t07_1_both_languages_hold_the_same_pages() {
    let guide_dir = docs_dir().join("guide");
    check_same_pages(&guide_dir).unwrap();

    let tmp = temp_dir("same-pages");
    fs::create_dir_all(tmp.join("en")).unwrap();
    fs::create_dir_all(tmp.join("fr")).unwrap();
    fs::write(tmp.join("en/index.md"), "# En\n").unwrap();
    fs::write(tmp.join("fr/index.md"), "# Fr\n").unwrap();
    fs::write(tmp.join("en/only-en.md"), "# Only\n").unwrap();
    assert!(check_same_pages(&tmp).is_err());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn t07_2_each_page_has_same_headings_and_code_blocks_in_both_languages() {
    let guide_dir = docs_dir().join("guide");
    let pages = check_same_pages(&guide_dir).unwrap();
    for name in pages {
        let en = fs::read_to_string(guide_dir.join("en").join(&name)).unwrap();
        let fr = fs::read_to_string(guide_dir.join("fr").join(&name)).unwrap();
        check_headings_and_code_blocks(&en, &fr).unwrap();
    }

    assert!(
        check_headings_and_code_blocks(
            "# A\n```sh\nwzdr status\n```\n",
            "# B\n```sh\nwzdr doctor\n```\n"
        )
        .is_err()
    );
}

#[test]
fn t07_3_every_wzdr_command_and_flag_exists() {
    let mut leaves = BTreeMap::new();
    walk_cli(&[], &mut leaves);

    let guide_dir = docs_dir().join("guide");
    for lang in ["en", "fr"] {
        for name in list_md_files(&guide_dir.join(lang)) {
            let content = fs::read_to_string(guide_dir.join(lang).join(name)).unwrap();
            check_wzdr_commands(&content, &leaves).unwrap();
        }
    }

    assert!(check_wzdr_commands("# Cmd\n`wzdr nosuch`\n", &leaves).is_err());
}

#[test]
fn t07_4_every_link_between_pages_resolves_with_its_anchor() {
    let docs_root = docs_dir();
    let guide_dir = docs_root.join("guide");
    for lang in ["en", "fr"] {
        for name in list_md_files(&guide_dir.join(lang)) {
            let path = guide_dir.join(lang).join(name);
            let content = fs::read_to_string(&path).unwrap();
            check_links(&path, &content, &docs_root).unwrap();
        }
    }

    let tmp = temp_dir("links");
    fs::write(tmp.join("a.md"), "# Title\n\nSee [missing](b.md#no-such-heading).\n").unwrap();
    fs::write(tmp.join("b.md"), "# Real Heading\n").unwrap();
    assert!(
        check_links(&tmp.join("a.md"), &fs::read_to_string(tmp.join("a.md")).unwrap(), &tmp)
            .is_err()
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn t07_5_no_page_exceeds_max_guide_bytes() {
    let guide_dir = docs_dir().join("guide");
    for lang in ["en", "fr"] {
        for name in list_md_files(&guide_dir.join(lang)) {
            let path = guide_dir.join(lang).join(name);
            let content = fs::read_to_string(&path).unwrap();
            check_size(&path, &content).unwrap();
        }
    }

    let too_big = "a".repeat(MAX_GUIDE_BYTES + 1);
    assert!(check_size(Path::new("big.md"), &too_big).is_err());
}

#[test]
fn t07_6_no_raw_html_or_image_in_guide_pages() {
    let guide_dir = docs_dir().join("guide");
    for lang in ["en", "fr"] {
        for name in list_md_files(&guide_dir.join(lang)) {
            let content = fs::read_to_string(guide_dir.join(lang).join(name)).unwrap();
            check_no_html_or_images(&content).unwrap();
        }
    }

    assert!(check_no_html_or_images("# H\n<script>alert(1)</script>\n").is_err());
    assert!(check_no_html_or_images("# H\n![img](a.png)\n").is_err());
    let picture = "![The board](../../html/images/en/board.webp)";
    assert!(check_no_html_or_images(picture).is_ok());
    for refused in [
        "![x](https://example.com/a.webp)",
        "![x](../../html/images/de/board.webp)",
        "![x](../../html/images/en/../board.webp)",
        "![](../../html/images/en/board.webp)",
        "![x](../../html/images/en/board.webp) ![y](https://example.com/a.webp)",
    ] {
        assert!(check_no_html_or_images(refused).is_err(), "{refused}");
    }
}

/// One row of `docs/inventory.md`: its kind, the item, the guide's page, and the words that find it there.
struct Row {
    kind: String,
    item: String,
    page: String,
    found: [String; 2],
}

fn inventory() -> Vec<Row> {
    let text = fs::read_to_string(docs_dir().join("inventory.md")).unwrap();
    text.lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| Kind "))
        .map(|line| {
            let cells: Vec<String> =
                line.trim_matches('|').split('|').map(|c| c.trim().to_owned()).collect();
            let [kind, item, page, en, fr] = cells.try_into().unwrap();
            Row { kind, item, page, found: [en, fr] }
        })
        .collect()
}

/// Every `path="…"` of the application's routes.
fn routes() -> BTreeSet<String> {
    let app = fs::read_to_string(docs_dir().join("../app/src/App.tsx")).unwrap();
    app.split(" path=\"").skip(1).map(|rest| rest.split('"').next().unwrap().to_owned()).collect()
}

/// The keys of `config.toml`. The struct is written whole: a new field does not compile until it is here.
fn config_keys() -> BTreeSet<String> {
    let text = Some("x".to_owned());
    let config = Config {
        config_version: 2,
        server: ServerConfig { port: 1 },
        sandbox: SandboxConfig {
            mount: vec![MountConfig { path: "x".into(), access: "ro".into() }],
            env: BTreeMap::from([("A".into(), "b".into())]),
        },
        harness: BTreeMap::from([(
            "id".into(),
            HarnessConfig { program: text.clone(), auth: Some("token_file".into()) },
        )]),
        lead: LeadConfig { harness: "x".into() },
        forge: ForgeConfig { program: text },
    };
    let table: toml::Table = config.to_toml().parse().unwrap();
    let mut keys = BTreeSet::new();
    for (name, value) in &table {
        match value.as_table() {
            None => {
                keys.insert(name.clone());
            }
            Some(fields) if name == "harness" => {
                for field in fields["id"].as_table().unwrap().keys() {
                    keys.insert(format!("harness.<id>.{field}"));
                }
            }
            Some(fields) => keys.extend(fields.keys().map(|f| format!("{name}.{f}"))),
        }
    }
    keys
}

/// What the code holds and the inventory has no row for.
fn missing_rows(rows: &[Row], kind: &str, held: &BTreeSet<String>) -> Vec<String> {
    let listed: BTreeSet<&str> =
        rows.iter().filter(|r| r.kind == kind).map(|r| r.item.as_str()).collect();
    held.iter()
        .filter(|item| !listed.contains(item.as_str()))
        .map(|item| format!("docs/inventory.md has no « {kind} » row for `{item}`"))
        .collect()
}

#[test]
fn t08_1_the_inventory_has_a_row_for_everything_the_code_holds() {
    let rows = inventory();
    let mut leaves = BTreeMap::new();
    walk_cli(&[], &mut leaves);
    let commands: BTreeSet<String> = leaves.keys().map(|c| format!("wzdr {c}")).collect();
    let settings: BTreeSet<String> = Settings::KEYS.iter().map(|k| (*k).to_owned()).collect();
    let tabs: BTreeSet<String> = {
        let text = fs::read_to_string(docs_dir().join("../app/src/i18n/en/settings.json")).unwrap();
        text.split("\"settings.tabs.")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().to_owned())
            .filter(|tab| tab != "label")
            .collect()
    };
    assert!(routes().len() > 5 && tabs.len() > 5, "the code's lists are not read");

    let mut missing = missing_rows(&rows, "command", &commands);
    missing.extend(missing_rows(&rows, "setting", &settings));
    missing.extend(missing_rows(&rows, "screen", &routes()));
    missing.extend(missing_rows(&rows, "settings page", &tabs));
    missing.extend(missing_rows(&rows, "config.toml", &config_keys()));
    assert!(missing.is_empty(), "{}", missing.join("\n"));

    let without: Vec<Row> = inventory().into_iter().filter(|r| r.item != "wzdr why").collect();
    assert_eq!(missing_rows(&without, "command", &commands).len(), 1);
}

#[test]
fn t08_2_every_row_of_the_inventory_is_on_its_page_in_both_languages() {
    let mut missing = Vec::new();
    for row in inventory() {
        for (lang, words) in ["en", "fr"].into_iter().zip(&row.found) {
            let page = docs_dir().join(format!("guide/{lang}/{}.md", row.page));
            let text = fs::read_to_string(&page).unwrap_or_default();
            if words.is_empty() || !text.contains(words.as_str()) {
                missing.push(format!("{lang}/{}.md lacks « {words} » ({})", row.page, row.item));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
