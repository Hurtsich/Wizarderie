//! clap's usage errors in French. clap has no catalogue of its own: the common kinds are written
//! again from the error's context, the others are left as clap says them.

use clap::error::{ContextKind, ContextValue, Error, ErrorKind};

/// The French of `error`, or `None` for a kind this page does not know (and for `--help` and
/// `--version`, which the translated command already speaks).
pub fn french(error: &Error) -> Option<String> {
    let one = |kind| match error.get(kind) {
        Some(ContextValue::String(value)) => Some(value.clone()),
        Some(ContextValue::Strings(values)) => Some(values.join(", ")),
        _ => None,
    };
    let many = |kind| match error.get(kind) {
        Some(ContextValue::String(value)) => vec![value.clone()],
        Some(ContextValue::Strings(values)) => values.clone(),
        _ => Vec::new(),
    };
    let arg = one(ContextKind::InvalidArg);
    let message = match error.kind() {
        ErrorKind::UnknownArgument => format!("argument inattendu '{}'", arg?),
        ErrorKind::InvalidSubcommand => {
            format!("commande inconnue '{}'", one(ContextKind::InvalidSubcommand)?)
        }
        ErrorKind::InvalidValue => {
            let value = one(ContextKind::InvalidValue)?;
            let mut text = match value.is_empty() {
                true => format!("une valeur est attendue pour '{}'", arg?),
                false => format!("valeur '{value}' refusée pour '{}'", arg?),
            };
            let valid = many(ContextKind::ValidValue);
            if !valid.is_empty() {
                text.push_str(&format!("\n  [valeurs possibles : {}]", valid.join(", ")));
            }
            text
        }
        ErrorKind::ValueValidation => {
            let value = one(ContextKind::InvalidValue)?;
            let mut text = format!("valeur '{value}' refusée pour '{}'", arg?);
            if let Some(source) = std::error::Error::source(error) {
                text.push_str(&format!(" : {source}"));
            }
            text
        }
        ErrorKind::MissingRequiredArgument => {
            let missing = many(ContextKind::InvalidArg).join("\n  ");
            format!("il manque des arguments obligatoires :\n  {missing}")
        }
        ErrorKind::ArgumentConflict => {
            let other = one(ContextKind::PriorArg)?;
            format!("l'argument '{}' ne va pas avec '{other}'", arg?)
        }
        ErrorKind::MissingSubcommand => "il manque une commande".to_owned(),
        _ => return None,
    };

    let mut text = format!("erreur : {message}\n");
    let near = [
        (ContextKind::SuggestedSubcommand, "commande"),
        (ContextKind::SuggestedArg, "argument"),
        (ContextKind::SuggestedValue, "valeur"),
    ];
    for (kind, what) in near {
        let found = many(kind);
        if !found.is_empty() {
            let found = found.iter().map(|f| format!("'{f}'")).collect::<Vec<_>>().join(", ");
            text.push_str(&format!("\n  conseil : {what} proche : {found}\n"));
        }
    }
    if let Some(ContextValue::StyledStrs(tips)) = error.get(ContextKind::Suggested) {
        for tip in tips {
            let tip = tip
                .to_string()
                .replace("to pass ", "pour passer ")
                .replace(" as a value, use ", " comme valeur, écrivez ");
            text.push_str(&format!("\n  conseil : {tip}\n"));
        }
    }
    if let Some(ContextValue::StyledStr(usage)) = error.get(ContextKind::Usage) {
        let usage = usage.to_string().replacen("Usage:", "Utilisation :", 1);
        text.push_str(&format!("\n{}\n", usage.trim_end()));
    }
    text.push_str("\nPour en savoir plus, essayez '--help'.");
    Some(text)
}
