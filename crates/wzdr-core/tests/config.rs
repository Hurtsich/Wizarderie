//! `config.toml` (plan §6.5).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::config::{CONFIG_VERSION, Config, ForgeConfig, HarnessConfig, MountConfig};

#[track_caller]
fn refusal(text: &str) -> String {
    let error = Config::parse(text).unwrap_err();
    assert_eq!(error.status(), 400, "{error}");
    error.message().to_owned()
}

#[test]
fn t14_the_file_round_trips() {
    let initial = Config::initial();
    assert_eq!((initial.server.port, initial.lead.harness.as_str()), (7717, "claude-code"));
    assert_eq!(Config::parse(&initial.to_toml()).unwrap(), (initial, None));

    let mut full = Config::initial();
    full.sandbox.mount.push(MountConfig { path: "~/.cache".into(), access: "rw".into() });
    full.sandbox.env.insert("A".into(), "{home}/a".into());
    let harness = HarnessConfig { program: Some("claude".into()), auth: Some("token_file".into()) };
    full.harness.insert("claude-code".into(), harness);
    assert_eq!(Config::parse(&full.to_toml()).unwrap(), (full, None));

    // A section left out keeps its initial value.
    let short = format!("config_version = {CONFIG_VERSION}\n");
    assert_eq!(Config::parse(&short).unwrap().0, Config::initial());
}

#[test]
fn t14_another_version_is_refused_by_name() {
    for version in ["0", "3", "\"2\""] {
        let sentence = refusal(&format!("config_version = {version}\n[unheard_of]\n"));
        assert!(sentence.contains(&format!("config_version = {version}")), "{sentence}");
    }
    assert!(refusal("").contains("no `config_version`"));
}

#[test]
fn t14_unknown_keys_and_bad_values_are_refused() {
    for text in [
        "surprise = 1",
        "[server]\nsurprise = 1",
        "[sandbox]\nsurprise = 1",
        "[[sandbox.mount]]\npath = \"/a\"\naccess = \"ro\"\nsurprise = 1",
        "[[sandbox.mount]]\npath = \"/a\"\naccess = \"write\"",
        "[harness.claude-code]\nsurprise = 1",
        "[harness.claude-code]\nauth = \"magic\"",
        "[lead]\nsurprise = 1",
        "[server]\nport = 70000",
        "not toml at all",
    ] {
        refusal(&format!("config_version = {CONFIG_VERSION}\n{text}\n"));
    }
}

#[test]
fn t10_an_older_file_is_migrated_and_the_forge_is_checked() {
    let older = "config_version = 1\n\n[server]\nport = 4242\n";
    let (config, from) = Config::parse(older).unwrap();
    assert_eq!((config.config_version, config.server.port, from), (2, 4242, Some(1)));
    assert_eq!(config.forge, ForgeConfig::default());
    assert_eq!(Config::parse(&config.to_toml()).unwrap(), (config, None));

    let named = "config_version = 2\n[forge]\nprogram = \"/opt/gh\"\n";
    let (config, from) = Config::parse(named).unwrap();
    assert_eq!((config.forge.program.as_deref(), from), (Some("/opt/gh"), None));

    let unknown = refusal("config_version = 2\n[forge]\nsurprise = 1\n");
    assert!(unknown.contains("surprise"), "{unknown}");
    let later = refusal("config_version = 3\n");
    assert!(later.contains("config_version = 3"), "{later}");
}
