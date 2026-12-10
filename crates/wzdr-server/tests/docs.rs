//! Test 15: `docs/api.md` names every route of `ROUTES`, and no other.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use wzdr_server::ROUTES;

const PAGE: &str = include_str!("../../../docs/api.md");

#[test]
fn t15_docs_api_names_every_route_and_no_other() {
    let from_routes: BTreeSet<(String, String)> =
        ROUTES.iter().map(|&(m, p)| (m.to_owned(), p.to_owned())).collect();

    let mut documented = BTreeSet::new();
    for segment in PAGE.split('`').skip(1).step_by(2) {
        if let Some((method, path)) = segment.split_once(' ')
            && matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE")
            && path.starts_with("/api/")
        {
            documented.insert((method.to_owned(), path.to_owned()));
        }
    }

    assert_eq!(documented, from_routes, "docs/api.md routes differ from ROUTES");
}
