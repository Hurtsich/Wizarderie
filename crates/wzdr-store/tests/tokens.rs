//! Tokens: made once, kept hashed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::model::Actor;
use wzdr_store::Store;

#[test]
fn t16_the_tokens_are_given_once_and_only_their_hashes_are_kept() {
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(&home.path().join("wzdr.db"), &home.path().join("backups"), 1).unwrap();

    let (user, lead) = store.ensure_tokens(2).unwrap().unwrap();
    assert_eq!(store.ensure_tokens(3).unwrap(), None);
    assert_ne!(user, lead);
    for token in [&user, &lead] {
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }
    assert_eq!(store.actor_for(&user).unwrap(), Some(Actor::Human));
    assert_eq!(store.actor_for(&lead).unwrap(), Some(Actor::Lead));
    assert_eq!(store.actor_for("nobody").unwrap(), None);

    // The database and its write-ahead log, as a thief would read them.
    let files: Vec<_> = std::fs::read_dir(home.path()).unwrap().map(|f| f.unwrap()).collect();
    assert!(files.iter().any(|f| f.file_name() == "wzdr.db-wal"));
    for file in files {
        let bytes = std::fs::read(file.path()).unwrap();
        for token in [&user, &lead] {
            let found = bytes.windows(token.len()).any(|w| w == token.as_bytes());
            assert!(!found, "a token in clear in {:?}", file.file_name());
        }
    }
}
