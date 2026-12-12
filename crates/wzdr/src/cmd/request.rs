//! `wzdr request …`: what somebody waits for from the user.

use std::io::Read as _;

use clap::Subcommand;
use serde_json::{Map, Value, json};
use wzdr_core::model::{FieldKind, Request};
use wzdr_core::text::answer_words;

use super::{Context, each, field, instant, text_or_stdin};
use crate::client::CliError;

#[derive(Subcommand)]
pub enum RequestCommand {
    /// Ask the user something, from a card
    Ask {
        /// The card's number
        card: i64,
        /// The question, or `-` to read it from standard input; not with `--source`
        #[arg(allow_hyphen_values = true)]
        text: Option<String>,
        /// What is waited for; not with `--source`
        #[arg(long, value_parser = ["decision", "trial", "validation"])]
        kind: Option<String>,
        /// One answer to choose from; a decision has 2 to 5; not with `--source`
        #[arg(long, value_name = "LABEL")]
        option: Vec<String>,
        /// The option the asker recommends, by its place counted from 1; a decision needs it
        #[arg(long, value_name = "N")]
        recommend: Option<usize>,
        /// A JSON file (`-`: standard input) holding the whole request: kind, text and form
        #[arg(long, value_name = "FILE")]
        source: Option<String>,
        /// Freeze the card until the answer
        #[arg(long)]
        freeze: bool,
    },
    /// Read a request as its page does
    Show {
        /// The request's number
        id: i64,
    },
    /// Answer a request (the user)
    Answer {
        /// The request's number
        id: i64,
        /// The id of the chosen option, `none`, or the verdict: passed, failed, approved, changes
        #[arg(long, value_name = "WORD")]
        choice: Option<String>,
        /// A field's value, `<field>=<value>`; may be given again
        #[arg(long = "set", value_name = "FIELD=VALUE")]
        set: Vec<String>,
        /// Words of one's own; `-` reads standard input
        #[arg(short = 'm', long, value_name = "TEXT")]
        message: Option<String>,
    },
    /// Say what was done with an answer
    Applied {
        /// The request's number
        id: i64,
        /// What was done; `-` reads standard input
        #[arg(short = 'm', long, value_name = "NOTE")]
        message: Option<String>,
    },
    /// Take a request back
    Withdraw {
        /// The request's number
        id: i64,
    },
    /// The requests, oldest first
    List {
        /// Only those still waiting
        #[arg(long)]
        open: bool,
    },
}

pub fn run(context: &Context, command: RequestCommand) -> Result<(), CliError> {
    match command {
        RequestCommand::Ask { card, text, kind, option, recommend, source, freeze } => {
            let mut body = match source {
                Some(source) => from_source(&source, &text, &kind, &option, recommend)?,
                None => from_flags(text, kind, &option, recommend)?,
            };
            if freeze {
                body["freeze"] = json!(true);
            }
            context.send("POST", &format!("/api/cards/{card}/requests"), &body, &line)
        }
        RequestCommand::Show { id } => context.get(&format!("/api/requests/{id}"), &show),
        RequestCommand::Answer { id, choice, set, message } => {
            let mut body = json!({"choice": choice});
            if !set.is_empty() {
                // The type of a field decides how its value is read.
                let request = context.client()?.get(&format!("/api/requests/{id}"))?;
                body["values"] = Value::Object(values(&request, &set)?);
            }
            if let Some(message) = message {
                body["text"] = json!(text_or_stdin(&message)?);
            }
            context.send("POST", &format!("/api/requests/{id}/answer"), &body, &line)
        }
        RequestCommand::Applied { id, message } => {
            let note = message.map(|m| text_or_stdin(&m)).transpose()?;
            let body = json!({"note": note});
            context.send("POST", &format!("/api/requests/{id}/applied"), &body, &line)
        }
        RequestCommand::Withdraw { id } => {
            context.send("POST", &format!("/api/requests/{id}/withdraw"), &json!({}), &line)
        }
        RequestCommand::List { open } => {
            let path = if open { "/api/requests?open=true" } else { "/api/requests" };
            context.get(path, &|requests| each(requests, "No request.", line))
        }
    }
}

/// The request the flags describe: the labels become options `o1`, `o2`…, the text is the reason.
fn from_flags(
    text: Option<String>,
    kind: Option<String>,
    options: &[String],
    recommend: Option<usize>,
) -> Result<Value, CliError> {
    let kind = kind.ok_or_else(|| {
        CliError::Usage(
            "give `--kind decision|trial|validation`, or the whole request in `--source`".into(),
        )
    })?;
    let text = text.ok_or_else(|| {
        CliError::Usage(
            "give the question: `wzdr request ask <card> \"<question>\" --kind …`".into(),
        )
    })?;
    let text = text_or_stdin(&text)?;
    let options: Vec<Value> = options
        .iter()
        .enumerate()
        .map(|(i, label)| {
            json!({"id": format!("o{}", i + 1), "label": label, "recommended": recommend == Some(i + 1)})
        })
        .collect();
    let why = if kind == "decision" { text.clone() } else { String::new() };
    Ok(json!({"kind": kind, "text": text, "form": {"options": options, "why": why}}))
}

/// The request a file holds; what the file already says is not said again on the command line.
fn from_source(
    source: &str,
    text: &Option<String>,
    kind: &Option<String>,
    options: &[String],
    recommend: Option<usize>,
) -> Result<Value, CliError> {
    if text.is_some() || kind.is_some() || !options.is_empty() || recommend.is_some() {
        return Err(CliError::Usage(
            "`--source` holds the whole request: leave out the text, `--kind`, `--option` and \
             `--recommend`"
                .into(),
        ));
    }
    let raw = if source == "-" {
        let mut read = String::new();
        std::io::stdin()
            .read_to_string(&mut read)
            .map_err(|e| CliError::Usage(format!("cannot read standard input: {e}")))?;
        read
    } else {
        std::fs::read_to_string(source)
            .map_err(|e| CliError::Usage(format!("cannot read `{source}`: {e}")))?
    };
    serde_json::from_str(&raw)
        .map_err(|e| CliError::Usage(format!("`{source}` is not a JSON request: {e}")))
}

/// `--set field=value` as the field's own type: a tick, a number, or a text.
fn values(request: &Value, set: &[String]) -> Result<Map<String, Value>, CliError> {
    let fields = request["form"]["fields"].as_array().cloned().unwrap_or_default();
    let mut out = Map::new();
    for pair in set {
        let (key, raw) = pair
            .split_once('=')
            .ok_or_else(|| CliError::Usage(format!("`--set {pair}`: write `<field>=<value>`")))?;
        let kind = fields.iter().find(|f| f["id"] == key).map(|f| f["kind"]["type"].clone());
        let value = match kind.as_ref().and_then(Value::as_str) {
            Some("check") => match raw {
                "true" => json!(true),
                "false" => json!(false),
                _ => {
                    return Err(CliError::Usage(format!(
                        "`{key}` is a tick: write `true` or `false`"
                    )));
                }
            },
            Some("number") => {
                raw.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| json!(n)).ok_or_else(
                    || CliError::Usage(format!("`{key}` is a number: `{raw}` is not")),
                )?
            }
            _ => json!(raw),
        };
        out.insert(key.to_owned(), value);
    }
    Ok(out)
}

fn state(request: &Value) -> &'static str {
    if !request["applied_at"].is_null() {
        "applied"
    } else if !request["answered_at"].is_null() {
        "answered, to apply"
    } else if !request["withdrawn_at"].is_null() {
        "withdrawn"
    } else {
        "open"
    }
}

fn line(request: &Value) -> String {
    let mut text = format!(
        "request {} · card #{} · {} by {} · {}\n  {}",
        field(request, "id"),
        field(request, "card_id"),
        field(request, "kind"),
        field(request, "asked_by"),
        state(request),
        field(request, "text")
    );
    for option in request["form"]["options"].as_array().into_iter().flatten() {
        let star = if option["recommended"] == true { " (recommended)" } else { "" };
        text.push_str(&format!("\n  {} · {}{star}", field(option, "id"), field(option, "label")));
    }
    if let Ok(typed) = serde_json::from_value::<Request>(request.clone())
        && typed.answer.is_some()
    {
        text.push_str(&format!("\n  → {}", answer_words(&typed)));
        if let Some(by) = &typed.applied_by {
            let note = typed.applied_note.as_deref().map(|n| format!(": {n}")).unwrap_or_default();
            text.push_str(&format!("\n  applied by {by}{note}"));
        }
    }
    text
}

fn list(title: &str, items: &Value) -> Option<String> {
    let lines: Vec<String> = items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|item| format!("  - {item}"))
        .collect();
    (!lines.is_empty()).then(|| format!("{title}:\n{}", lines.join("\n")))
}

/// The request as its page reads it: each part of the form that is not empty, under its name.
fn show(value: &Value) -> String {
    let Ok(request) = serde_json::from_value::<Request>(value.clone()) else {
        return line(value);
    };
    let form = &value["form"];
    let mut parts = vec![format!(
        "request {} · card #{} · {} · {}\n{}\nasked by {} on {}",
        request.id,
        request.card_id,
        field(value, "kind"),
        state(value),
        request.text,
        request.asked_by,
        instant(&value["asked_at"]),
    )];
    if !request.form.context.trim().is_empty() {
        parts.push(format!("Context:\n{}", request.form.context.trim()));
    }
    if !request.form.options.is_empty() {
        let mut text = String::from("Options:");
        for o in &request.form.options {
            let star = if o.recommended { " (recommended)" } else { "" };
            text.push_str(&format!("\n  {} · {}{star}", o.id, o.label));
            if !o.implies.is_empty() {
                text.push_str(&format!("\n      implies: {}", o.implies));
            }
            for pro in &o.pros {
                text.push_str(&format!("\n      + {pro}"));
            }
            for con in &o.cons {
                text.push_str(&format!("\n      - {con}"));
            }
        }
        parts.push(text);
    }
    if !request.form.why.trim().is_empty() {
        parts.push(format!("Why:\n{}", request.form.why.trim()));
    }
    parts.extend(list("Steps", &form["steps"]));
    parts.extend(list("Criteria", &form["criteria"]));
    if !request.form.fields.is_empty() {
        let mut text = String::from("Fields:");
        for f in &request.form.fields {
            let kind = match &f.kind {
                FieldKind::Text => "text".to_owned(),
                FieldKind::Long => "long text".to_owned(),
                FieldKind::Number { unit: Some(unit) } => format!("number, {unit}"),
                FieldKind::Number { unit: None } => "number".to_owned(),
                FieldKind::Check => "tick".to_owned(),
                FieldKind::Choice { options } => format!("one of {}", options.join(", ")),
            };
            let required = if f.required { ", required" } else { "" };
            text.push_str(&format!("\n  {} · {} ({kind}{required})", f.id, f.label));
        }
        parts.push(text);
    }
    if !request.form.links.is_empty() {
        let links: Vec<String> =
            request.form.links.iter().map(|l| format!("  {} · {}", l.text, l.url)).collect();
        parts.push(format!("Links:\n{}", links.join("\n")));
    }
    if request.answer.is_some() {
        let who = request.answered_by.as_deref().unwrap_or("?");
        parts.push(format!(
            "Answer by {who} on {}:\n  {}",
            instant(&value["answered_at"]),
            answer_words(&request)
        ));
    }
    if let (Some(by), Some(at)) = (&request.applied_by, &value["applied_at"].as_i64()) {
        let note = request.applied_note.as_deref().map(|n| format!(": {n}")).unwrap_or_default();
        parts.push(format!("Applied by {by} on {}{note}", instant(&json!(at))));
    }
    parts.join("\n\n")
}
