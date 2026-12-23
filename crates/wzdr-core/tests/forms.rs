//! What is checked when a request is asked (plan I2 §7.3), and the shape of its source (§7.1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};
use wzdr_core::model::*;
use wzdr_core::rules::{MAX_ITEM, MAX_LABEL, MAX_LIST, MAX_QUESTION, form_problems};

/// The source of §7.1, word for word.
fn source() -> Value {
    json!({
      "kind": "decision",
      "text": "Which width for the tile's glyph?",
      "form": {
        "context": "The glyph is cut at 11 mm today. Two prints came back hard to read at arm's length.",
        "options": [
          {"id": "keep", "label": "Keep 11 mm", "implies": "nothing changes",
           "pros": ["no reprint"], "cons": ["still hard to read"], "recommended": false},
          {"id": "wider", "label": "Go to 12 mm", "implies": "the twelve tiles are printed again",
           "pros": ["reads at arm's length"], "cons": ["three hours of printing"], "recommended": true}
        ],
        "why": "The reprint is cheap and the complaint came twice.",
        "fields": [
          {"id": "by_when", "label": "Needed by", "kind": {"type": "text"}, "required": false}
        ],
        "links": [{"text": "the two prints", "url": "https://example.org/prints"}]
      }
    })
}

fn new(value: Value) -> NewRequest {
    serde_json::from_value(value).unwrap()
}

/// The source with one change, as a `NewRequest`.
fn changed(edit: impl FnOnce(&mut Value)) -> NewRequest {
    let mut value = source();
    edit(&mut value);
    new(value)
}

fn trial() -> Value {
    json!({"kind": "trial", "text": "Try the glyph", "form": {"steps": ["print it", "read it"]}})
}

#[test]
fn t1_a_form_with_five_faults_is_refused_once_with_the_five_in_order() {
    let request = changed(|v| {
        v["text"] = json!("a\nb");
        v["form"]["options"] = json!([
            {"id": "Keep 11", "label": "A", "recommended": false},
            {"id": "none", "label": "A", "recommended": false},
        ]);
        v["form"]["why"] = json!("");
        v["form"]["links"] = json!([{"text": "x", "url": "ftp://x"}]);
    });
    let problems = form_problems(&request);
    let places: Vec<&str> = problems.iter().map(|p| p.split(':').next().unwrap()).collect();
    assert_eq!(
        places,
        [
            "text",
            "recommended",
            "why",
            "options[0].id",
            "options[1].id",
            "options[1].label",
            "links[0].url"
        ],
        "{problems:?}"
    );
    // Through `check_ask`, one refusal holds them all, in that order.
    let card = Card {
        pull_request: None,
        id: 1,
        project_id: 1,
        parent_id: None,
        title: String::new(),
        description: String::new(),
        status: Status::InProgress,
        position: 1.0,
        priority: Priority::Medium,
        assignee: None,
        reviewer: None,
        review_state: None,
        reviewed_by: None,
        reviewed_harness: None,
        approved_sha: None,
        validated_by: None,
        validated_at: None,
        validated_sha: None,
        delegated: false,
        returned_cause: None,
        frozen: None,
        proposal: None,
        gesture_for: None,
        entry_seq: 1,
        entered_at: 0,
        rework_rounds: 0,
        merged_sha: None,
        merged_at: None,
        created_by: "user".into(),
        created_at: 0,
        updated_at: 0,
        archived_at: None,
        repo: None,
    };
    let refusal = wzdr_core::rules::check_ask(&Actor::Human, &card, &request).unwrap_err();
    assert_eq!(refusal.status(), 400);
    let message = refusal.message().to_owned();
    assert!(message.starts_with("the form is refused (7 problems): "), "{message}");
    let mut at = 0;
    for problem in &problems {
        let found = message[at..].find(problem.as_str()).unwrap_or_else(|| panic!("{problem}"));
        at += found + problem.len();
    }
    // One fault is « 1 problem ».
    let one = changed(|v| v["form"]["why"] = json!(""));
    let refusal = wzdr_core::rules::check_ask(&Actor::Human, &card, &one).unwrap_err();
    assert!(refusal.message().starts_with("the form is refused (1 problem): "));
}

#[test]
fn t2_each_problem_of_the_list_alone() {
    let long = |n: usize| "x".repeat(n);
    let rows: Vec<(&str, NewRequest, &str)> = vec![
        // 1. The question.
        ("long question", changed(|v| v["text"] = json!(long(MAX_QUESTION + 1))), "text:"),
        ("two-line question", changed(|v| v["text"] = json!("a\nb")), "text:"),
        // 2. Options, recommendation, reason.
        (
            "one option",
            changed(|v| {
                v["form"]["options"].as_array_mut().unwrap().remove(0);
            }),
            "options: a decision offers 2 to 5",
        ),
        (
            "six options",
            changed(|v| {
                let options: Vec<Value> = (0..6)
                    .map(|i| json!({"id": format!("o{i}"), "label": format!("L{i}"), "recommended": i == 0}))
                    .collect();
                v["form"]["options"] = json!(options);
            }),
            "options: a decision offers 2 to 5",
        ),
        (
            "two recommended",
            changed(|v| v["form"]["options"][0]["recommended"] = json!(true)),
            "recommended:",
        ),
        (
            "none recommended",
            changed(|v| v["form"]["options"][1]["recommended"] = json!(false)),
            "recommended:",
        ),
        ("no why", changed(|v| v["form"]["why"] = json!(" ")), "why:"),
        (
            "a trial with options",
            changed(|v| {
                v["kind"] = json!("trial");
                v["form"]["steps"] = json!(["go"]);
            }),
            "options: a trial has no options",
        ),
        // 3. An option's id and label.
        (
            "none as an id",
            changed(|v| v["form"]["options"][0]["id"] = json!("none")),
            "options[0].id: `none`",
        ),
        (
            "a doubled id",
            changed(|v| v["form"]["options"][1]["id"] = json!("keep")),
            "options[1].id: `keep` is already",
        ),
        (
            "a doubled label",
            changed(|v| v["form"]["options"][1]["label"] = json!("Keep 11 mm")),
            "options[1].label: `Keep 11 mm` is already",
        ),
        (
            "a bad id",
            changed(|v| v["form"]["options"][0]["id"] = json!("Keep 11")),
            "options[0].id: `Keep 11` is not an id",
        ),
        (
            "a long label",
            changed(|v| v["form"]["options"][0]["label"] = json!(long(MAX_LABEL + 1))),
            "options[0].label:",
        ),
        // 4. A trial's steps.
        (
            "a trial with no step",
            new(json!({"kind": "trial", "text": "Try it"})),
            "steps: a trial has at least one step",
        ),
        // 5. The lists.
        (
            "too many steps",
            new(json!({"kind": "trial", "text": "t", "form": {"steps": vec!["s"; MAX_LIST + 1]}})),
            "steps: at most 12 items",
        ),
        (
            "an empty item",
            new(json!({"kind": "validation", "text": "t", "form": {"criteria": ["a", " "]}})),
            "criteria[1]:",
        ),
        (
            "a long item",
            new(
                json!({"kind": "validation", "text": "t", "form": {"criteria": [long(MAX_ITEM + 1)]}}),
            ),
            "criteria[0]: at most 500",
        ),
        (
            "a long pro",
            changed(|v| v["form"]["options"][0]["pros"] = json!([long(MAX_ITEM + 1)])),
            "options[0].pros[0]:",
        ),
        // 6. The fields.
        (
            "a bad field id",
            changed(|v| v["form"]["fields"][0]["id"] = json!("By When")),
            "fields[0].id:",
        ),
        (
            "a doubled field id",
            changed(|v| {
                let first = v["form"]["fields"][0].clone();
                v["form"]["fields"].as_array_mut().unwrap().push(first);
            }),
            "fields[1].id: `by_when` is already",
        ),
        (
            "a field with no label",
            changed(|v| v["form"]["fields"][0]["label"] = json!(" ")),
            "fields[0].label:",
        ),
        (
            "a choice field with one option",
            changed(|v| {
                v["form"]["fields"][0]["kind"] = json!({"type": "choice", "options": ["a"]})
            }),
            "fields[0].kind.options:",
        ),
        (
            "a choice field with a doubled option",
            changed(|v| {
                v["form"]["fields"][0]["kind"] = json!({"type": "choice", "options": ["a", "a"]})
            }),
            "fields[0].kind.options:",
        ),
        (
            "thirteen fields",
            changed(|v| {
                let fields: Vec<Value> = (0..13)
                    .map(
                        |i| json!({"id": format!("f{i}"), "label": "F", "kind": {"type": "check"}}),
                    )
                    .collect();
                v["form"]["fields"] = json!(fields);
            }),
            "fields: at most 12",
        ),
        // 7. The links.
        (
            "a link that is not http",
            changed(|v| v["form"]["links"][0]["url"] = json!("file:///etc/passwd")),
            "links[0].url:",
        ),
        (
            "a link with no text",
            changed(|v| v["form"]["links"][0]["text"] = json!("")),
            "links[0].text:",
        ),
        (
            "nine links",
            changed(|v| {
                v["form"]["links"] = json!(vec![json!({"text": "t", "url": "http://x"}); 9])
            }),
            "links: at most 8",
        ),
        // 8. The context.
        (
            "a huge context",
            changed(|v| v["form"]["context"] = json!(long(wzdr_core::rules::MAX_COMMENT + 1))),
            "context:",
        ),
    ];
    for (name, request, fragment) in rows {
        let problems = form_problems(&request);
        assert_eq!(problems.len(), 1, "{name}: {problems:?}");
        assert!(problems[0].contains(fragment), "{name}: {problems:?} lacks `{fragment}`");
    }
    // The other kinds are well formed without a decision's parts.
    assert!(form_problems(&new(trial())).is_empty());
    assert!(form_problems(&new(json!({"kind": "validation", "text": "ok?"}))).is_empty());
}

#[test]
fn t3_the_source_reads_and_is_written_back_as_the_same_json() {
    let value = source();
    let request = new(value.clone());
    assert!(form_problems(&request).is_empty(), "{:?}", form_problems(&request));
    assert_eq!(request.form.options.len(), 2);
    assert!(matches!(request.form.fields[0].kind, FieldKind::Text));
    assert!(!request.freeze);
    let mut written = serde_json::to_value(&request).unwrap();
    // `freeze` is the request's own, not part of the source.
    assert_eq!(written.as_object_mut().unwrap().remove("freeze"), Some(json!(false)));
    // Members the source does not carry come back empty: compare what the source says.
    let form = written["form"].as_object().unwrap();
    for (key, expected) in value["form"].as_object().unwrap() {
        assert_eq!(&form[key], expected, "{key}");
    }
    assert_eq!(written["kind"], value["kind"]);
    assert_eq!(written["text"], value["text"]);
    // A form may be `{}`, and a missing form is one.
    assert_eq!(
        new(json!({"kind": "validation", "text": "ok?", "form": {}})).form,
        RequestForm::default()
    );
    assert_eq!(new(json!({"kind": "validation", "text": "ok?"})).form, RequestForm::default());
    // A value that is none of the three is refused by serde.
    let list =
        serde_json::from_value::<RequestAnswer>(json!({"choice": "a", "values": {"w": [1]}}));
    assert!(list.is_err());
    let answer: RequestAnswer =
        serde_json::from_value(json!({"choice": "a", "values": {"n": 12.5, "ok": true, "t": "x"}}))
            .unwrap();
    assert_eq!(answer.values["n"], FieldValue::Number(12.5));
    assert_eq!(answer.values["ok"], FieldValue::Check(true));
    assert_eq!(answer.values["t"], FieldValue::Text("x".into()));
}
