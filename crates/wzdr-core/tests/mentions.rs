//! Who a comment names (plan §9.2).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::mentions::{NAMES, parse};

#[test]
fn t1_the_parser_on_a_table_of_bodies() {
    let table: &[(&str, &[&str])] = &[
        ("@lead please look", &["lead"]),
        ("@lead. Thanks", &["lead"]),
        ("(@user)", &["user"]),
        ("ask @user, then @lead.", &["user", "lead"]),
        ("@lead and @lead again and @user and @user", &["user", "lead"]),
        // Not names.
        ("@leader", &[]),
        ("@lead-2", &[]),
        ("@lead_2", &[]),
        ("@Lead", &[]),
        ("@USER", &[]),
        ("me@lead.example", &[]),
        ("a@@lead", &[]),
        ("@", &[]),
        ("@users", &[]),
        // Code, quotes and indentation.
        ("```\n@lead\n```", &[]),
        ("~~~\n@user\n~~~", &[]),
        ("```\n@lead\nstill in the block", &[]),
        ("```\n@lead\n```\n@user", &["user"]),
        ("    @lead", &[]),
        ("\t@lead", &[]),
        ("> @lead said so", &[]),
        ("  > @lead said so", &[]),
        ("run `@lead` now", &[]),
        ("`@lead` then @user", &["user"]),
        ("`code` @lead", &["lead"]),
        // A line after a block is read again.
        ("text\n    @lead\n@user", &["user"]),
    ];
    for (body, expected) in table {
        assert_eq!(parse(body), *expected, "{body:?}");
    }
    assert_eq!(NAMES, ["user", "lead"]);
}
