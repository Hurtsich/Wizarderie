//! A refusal is written in the language the request asked for (`Accept-Language`), English by default.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::TestServer;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t_a_refusal_speaks_the_language_asked() {
    let srv = TestServer::start().await;
    let u = srv.user_token.clone();
    let repo = tempfile::tempdir().unwrap();
    let created = srv.http(
        "POST",
        "/api/projects",
        Some(&u),
        Some(&json!({"slug": "demo", "name": "Demo", "repo": repo.path()}).to_string()),
    );
    assert_eq!(created.status, 201, "{}", created.body);
    let card = srv.http(
        "POST",
        "/api/cards",
        Some(&u),
        Some(&json!({"project": "demo", "title": "T", "description": "d"}).to_string()),
    );
    let id = card.json()["id"].as_i64().unwrap();
    let path = format!("/api/cards/{id}/comments");
    let empty = json!({"body": " "}).to_string();

    let english = srv.http("POST", &path, Some(&u), Some(&empty));
    assert_eq!(english.status, 400, "{}", english.body);
    assert_eq!(english.json()["error"]["message"], "a comment is not empty: write something");

    let french =
        srv.http_headers("POST", &path, Some(&u), &[("Accept-Language", "fr")], Some(&empty));
    assert_eq!(french.status, 400);
    assert_eq!(
        french.json()["error"]["message"],
        "un commentaire n'est pas vide : écrivez quelque chose"
    );
    assert_eq!(french.json()["error"]["code"], "invalid", "the code stays the machine's word");

    // The door's own refusal, and a sentence no pattern knows (it stays as it was).
    let door =
        srv.http_headers("GET", "/api/cards", None, &[("Accept-Language", "fr-FR,fr;q=0.9")], None);
    assert_eq!(door.status, 401);
    assert_eq!(door.json()["error"]["message"], "jeton manquant");
    let unknown =
        srv.http_headers("POST", &path, Some(&u), &[("Accept-Language", "fr")], Some("{"));
    assert_eq!(unknown.status, 400);
    assert!(unknown.json()["error"]["message"].is_string());

    // A good answer is not touched.
    let ok = srv.http_headers("GET", &path, Some(&u), &[("Accept-Language", "fr")], None);
    assert_eq!(ok.status, 200, "{}", ok.body);

    // A refusal of C18: the answer of a request names its choice.
    let own = card_with_request(&srv, &u);
    let answer = json!({"text": "words alone"}).to_string();
    let english = srv.http("POST", &format!("/api/requests/{own}/answer"), Some(&u), Some(&answer));
    assert_eq!(english.status, 400, "{}", english.body);
    assert_eq!(
        english.json()["error"]["message"],
        "request 1 needs a `choice`: give one of `passed`, `failed`"
    );
    let french = srv.http_headers(
        "POST",
        &format!("/api/requests/{own}/answer"),
        Some(&u),
        &[("Accept-Language", "fr")],
        Some(&answer),
    );
    assert_eq!(
        french.json()["error"]["message"],
        "la demande 1 demande un `choice` : donnez l'un de `passed`, `failed`"
    );

    // A refusal of C29: a project cannot build on itself.
    let link = "/api/projects/demo/links/demo";
    let english = srv.http("PUT", link, Some(&u), None);
    assert_eq!(english.status, 400, "{}", english.body);
    assert_eq!(english.json()["error"]["message"], "a project cannot build on itself");
    let french = srv.http_headers("PUT", link, Some(&u), &[("Accept-Language", "fr")], None);
    assert_eq!(french.json()["error"]["message"], "un projet ne peut pas s'appuyer sur lui-même");

    // A refusal of C31: a specification saved from a version that is not the current one.
    let spec = "/api/projects/demo/spec";
    let first = json!({"text": "one", "base_version": 0}).to_string();
    assert_eq!(srv.http("PUT", spec, Some(&u), Some(&first)).status, 200);
    let stale = json!({"text": "two", "base_version": 0}).to_string();
    let english = srv.http("PUT", spec, Some(&u), Some(&stale));
    assert_eq!(english.status, 409, "{}", english.body);
    assert_eq!(
        english.json()["error"]["message"],
        "the specification changed since version 0 (it is at version 1): read it again, carry your \
         edit over, save again"
    );
    let french =
        srv.http_headers("PUT", spec, Some(&u), &[("Accept-Language", "fr")], Some(&stale));
    assert_eq!(
        french.json()["error"]["message"],
        "le cahier des charges a changé depuis la version 0 (il est à la version 1) : relisez-le, \
         reportez votre modification, enregistrez à nouveau"
    );
    let missing = srv.http_headers(
        "GET",
        "/api/projects/demo/spec/versions/9",
        Some(&u),
        &[("Accept-Language", "fr")],
        None,
    );
    assert_eq!(missing.status, 404);
    assert_eq!(
        missing.json()["error"]["message"],
        "il n'y a pas de version 9 du cahier des charges du projet `demo`"
    );

    // A refusal of C42: a card on a repository the project does not have.
    let body = json!({"project": "demo", "title": "T", "repo": "nope"}).to_string();
    let english = srv.http("POST", "/api/cards", Some(&u), Some(&body));
    assert_eq!(english.status, 400, "{}", english.body);
    assert_eq!(
        english.json()["error"]["message"],
        "project `demo` has no repository `nope`; it has: none"
    );
    let french =
        srv.http_headers("POST", "/api/cards", Some(&u), &[("Accept-Language", "fr")], Some(&body));
    assert_eq!(
        french.json()["error"]["message"],
        "le projet `demo` n'a pas de dépôt `nope` ; il a : none"
    );
}

/// A trial asked on a new card of `demo`; its number.
fn card_with_request(srv: &TestServer, user: &str) -> i64 {
    let card = srv.http(
        "POST",
        "/api/cards",
        Some(user),
        Some(&json!({"project": "demo", "title": "Q", "description": "d"}).to_string()),
    );
    let id = card.json()["id"].as_i64().unwrap();
    let ask = json!({"kind": "trial", "text": "try", "form": {"steps": ["go"]}}).to_string();
    let asked = srv.http("POST", &format!("/api/cards/{id}/requests"), Some(user), Some(&ask));
    assert_eq!(asked.status, 201, "{}", asked.body);
    asked.json()["id"].as_i64().unwrap()
}
