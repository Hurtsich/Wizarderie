//! `config.toml`: where the server listens and how the harnesses are reached (plan §6.5). What the board
//! does is a row of the settings, not this file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::Error;

pub const CONFIG_VERSION: u32 = 2;
/// The version before this one: read, and migrated.
const OLDER_VERSION: u32 = 1;
const DEFAULT_PORT: u16 = 7717;
const DEFAULT_LEAD_HARNESS: &str = "claude-code";
const ACCESS: [&str; 2] = ["ro", "rw"];
const AUTH: [&str; 2] = ["config_dir", "token_file"];

/// `~` and `{home}` in `path` are expanded by the caller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MountConfig {
    pub path: String,
    /// `ro` or `rw`.
    pub access: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SandboxConfig {
    pub mount: Vec<MountConfig>,
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HarnessConfig {
    pub program: Option<String>,
    /// `config_dir` or `token_file`.
    pub auth: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig { port: DEFAULT_PORT }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LeadConfig {
    pub harness: String,
}

impl Default for LeadConfig {
    fn default() -> Self {
        LeadConfig { harness: DEFAULT_LEAD_HARNESS.into() }
    }
}

/// The forge's program, for the projects that merge by pull request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForgeConfig {
    /// Else `gh`, found on the `PATH`.
    pub program: Option<String>,
}

/// A section the file leaves out keeps its initial value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub config_version: u32,
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub sandbox: SandboxConfig,
    #[serde(default)]
    pub harness: BTreeMap<String, HarnessConfig>,
    #[serde(default)]
    pub lead: LeadConfig,
    #[serde(default)]
    pub forge: ForgeConfig,
}

impl Config {
    pub fn initial() -> Config {
        Config {
            config_version: CONFIG_VERSION,
            server: ServerConfig::default(),
            sandbox: SandboxConfig::default(),
            harness: BTreeMap::new(),
            lead: LeadConfig::default(),
            forge: ForgeConfig::default(),
        }
    }

    /// `Some(v)`: the text was of the version `v` and was migrated.
    pub fn parse(text: &str) -> Result<(Config, Option<u32>), Error> {
        let table: toml::Table = text.parse().map_err(unreadable)?;
        let version = table.get("config_version").and_then(toml::Value::as_integer);
        let older = version == Some(i64::from(OLDER_VERSION));
        if !older && version != Some(i64::from(CONFIG_VERSION)) {
            let found = table.get("config_version").map_or_else(
                || "no `config_version`".into(),
                |v| format!("`config_version = {v}`"),
            );
            return Err(Error::Invalid(format!(
                "config.toml has {found}: this version of the tool reads `config_version = \
                 {CONFIG_VERSION}`"
            )));
        }
        let mut config: Config = toml::from_str(text).map_err(unreadable)?;
        config.check()?;
        config.config_version = CONFIG_VERSION;
        Ok((config, older.then_some(OLDER_VERSION)))
    }

    pub fn to_toml(&self) -> String {
        // These types always serialize; should one not, the text is refused when read back.
        toml::to_string(self).unwrap_or_else(|e| format!("# not written: {e}\n"))
    }

    fn check(&self) -> Result<(), Error> {
        for mount in &self.sandbox.mount {
            one_of("sandbox.mount.access", &mount.access, &ACCESS)?;
        }
        for harness in self.harness.values() {
            if let Some(auth) = &harness.auth {
                one_of("harness.auth", auth, &AUTH)?;
            }
        }
        Ok(())
    }
}

fn unreadable(error: toml::de::Error) -> Error {
    Error::Invalid(format!("config.toml cannot be read: {error}"))
}

fn one_of(key: &str, value: &str, allowed: &[&str]) -> Result<(), Error> {
    if allowed.contains(&value) {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "config.toml: `{value}` is not a value of `{key}`: give one of {}",
        allowed.join(", ")
    )))
}
