//! The command line's own sentences in two languages, chosen by `WZDR_LANG` (`fr…`: French, else
//! English — agents set nothing). A sentence is written where it is said, both languages side by
//! side ([`tr!`]); what clap says is in [`help`] and [`usage`].
//!
//! Not translated: what a harness reads (the hooks), the documents, keys and codes of `--json`, the words a user types back (columns,
//! priorities, ids, settings) and what the server composed. Decision
//! `2026-12-11-interface-languages`.

pub mod help;
pub mod usage;

use std::sync::OnceLock;

/// Whether this process speaks French.
pub fn french() -> bool {
    static FRENCH: OnceLock<bool> = OnceLock::new();
    *FRENCH.get_or_init(|| asks_french(std::env::var("WZDR_LANG").ok().as_deref()))
}

/// The server's rule for `Accept-Language` (`wzdr_core::refusals::localize`): the first tag.
fn asks_french(list: Option<&str>) -> bool {
    list.and_then(|list| list.split(',').next())
        .is_some_and(|tag| tag.trim().to_ascii_lowercase().starts_with("fr"))
}

/// One of two fixed words.
pub fn pick(en: &'static str, fr: &'static str) -> &'static str {
    if french() { fr } else { en }
}

/// `format!` of the English or of the French: `tr!("card {id}", "carte {id}")`, with the arguments of
/// `format!` after them when a sentence needs some (both take the same ones).
macro_rules! tr {
    ($en:literal, $fr:literal $(, $($arg:tt)*)?) => {
        if $crate::text::french() {
            format!($fr $(, $($arg)*)?)
        } else {
            format!($en $(, $($arg)*)?)
        }
    };
}
pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_tag_decides_as_on_the_server() {
        for french in ["fr", "FR", "fr-CH", " fr_FR.UTF-8 ", "fr, en;q=0.8"] {
            assert!(asks_french(Some(french)), "{french}");
        }
        for english in [None, Some(""), Some("en"), Some("en, fr"), Some("de")] {
            assert!(!asks_french(english), "{english:?}");
        }
    }
}
