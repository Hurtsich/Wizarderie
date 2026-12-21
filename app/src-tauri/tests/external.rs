#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../src/external.rs"]
pub mod external;

use external::{open, web_address};

#[test]
fn only_http_and_https_are_web_addresses() {
    assert!(web_address("https://example.org/a?b=1"));
    assert!(web_address("HTTP://example.org"));
    for refused in [
        "mailto:a@b.c",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "/relative",
        "ftp://example.org",
        "",
        "https://a b",
        "https://a\nb",
    ] {
        assert!(!web_address(refused), "{refused:?} must be refused");
    }
}

#[test]
fn open_refuses_what_is_not_a_web_address_before_any_program_runs() {
    assert!(open("file:///etc/passwd").is_err());
    assert!(open("-n https://x").is_err());
}
