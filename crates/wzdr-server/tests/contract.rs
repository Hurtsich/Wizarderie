//! Test 14: `openapi()` matches `ROUTES` and `openapi.json` on disk.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use wzdr_server::{ROUTES, openapi};

const ON_DISK: &str = include_str!("../../../openapi.json");

#[test]
fn t14_openapi_matches_routes_and_disk() {
    let mut from_routes = BTreeSet::new();
    for &(method, path) in ROUTES {
        assert!(
            from_routes.insert((method.to_owned(), path.to_owned())),
            "duplicate route {method} {path}"
        );
    }

    let doc = openapi();
    let mut from_doc = BTreeSet::new();
    for (path, item) in &doc.paths.paths {
        let methods = [
            ("GET", item.get.is_some()),
            ("POST", item.post.is_some()),
            ("PUT", item.put.is_some()),
            ("DELETE", item.delete.is_some()),
            ("OPTIONS", item.options.is_some()),
            ("HEAD", item.head.is_some()),
            ("PATCH", item.patch.is_some()),
            ("TRACE", item.trace.is_some()),
        ];
        for (method, present) in methods {
            if present {
                from_doc.insert((method.to_owned(), path.clone()));
            }
        }
    }

    assert_eq!(from_doc, from_routes, "openapi() routes differ from ROUTES");

    let serialized = format!("{}\n", doc.to_pretty_json().unwrap());
    assert_eq!(serialized, ON_DISK, "openapi.json on disk differs from openapi()");
}
