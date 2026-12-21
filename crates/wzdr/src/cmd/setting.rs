//! `wzdr setting …`. `GET /api/settings` answers with all of them under the names of its fields.

use crate::text::tr;
use clap::Subcommand;
use serde_json::{Value, json};
use wzdr_core::model::Settings;

use super::{Context, encoded, plain};
use crate::client::CliError;

/// The field of the API's answer that holds each key, in the order of [`Settings::KEYS`].
const FIELDS: [&str; 11] = [
    "delegation",
    "cross_harness",
    "max_runs",
    "paused",
    "run_max_secs",
    "verify_max_secs",
    "keep_days",
    "lead_project",
    "ui_language",
    "ui_theme",
    "ui_location",
];

#[derive(Subcommand)]
pub enum SettingCommand {
    /// All settings
    List,
    /// One setting
    Get { key: String },
    /// Change a setting (the user)
    Set {
        key: String,
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
}

pub fn run(context: &Context, command: SettingCommand) -> Result<(), CliError> {
    match command {
        SettingCommand::List => context.get("/api/settings", &lines),
        SettingCommand::Get { key } => {
            let field = field_of(&key)?;
            let settings = context.client()?.get("/api/settings")?;
            context.out.show(&settings[field], &written);
            Ok(())
        }
        SettingCommand::Set { key, value } => {
            let path = format!("/api/settings/{}", encoded(&key));
            context.send("PUT", &path, &json!({"value": value}), &lines)
        }
    }
}

fn field_of(key: &str) -> Result<&'static str, CliError> {
    let found = Settings::KEYS.iter().zip(FIELDS).find(|(name, _)| **name == key);
    found.map(|(_, field)| field).ok_or_else(|| {
        CliError::Usage(tr!(
            "unknown setting `{key}`: use one of {}",
            "réglage inconnu `{key}` : prenez l'un de {}",
            Settings::KEYS.join(", ")
        ))
    })
}

/// A value as `setting set` takes it.
fn written(value: &Value) -> String {
    match value {
        Value::Bool(true) => "on".to_owned(),
        Value::Bool(false) => "off".to_owned(),
        other => plain(other),
    }
}

fn lines(settings: &Value) -> String {
    let lines: Vec<String> = Settings::KEYS
        .iter()
        .zip(FIELDS)
        .map(|(key, field)| format!("{key} = {}", written(&settings[field])))
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key without its field would print empty.
    #[test]
    fn every_key_has_a_field_of_the_answer() {
        let answer = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(Settings::KEYS.len(), answer.as_object().unwrap().len());
        assert!(FIELDS.iter().all(|field| answer.get(field).is_some()));
    }
}
