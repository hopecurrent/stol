//! **`STOL-ask`.** The request an ask sends (plan item 40.6).

use std::time::Duration;

use serde_json::{Map, Value, json};
use stol_engine::{Ask, Question};

use super::request;
use crate::threading::SettledModel;

/// A model at `url`, named `gpt-oss`, with `key` and `body`.
fn model(key: Option<&str>, body: Value) -> SettledModel {
    SettledModel {
        url: "https://model.example/v1/chat/completions".to_string(),
        model: "gpt-oss".to_string(),
        key: key.map(str::to_string),
        limit: Duration::from_secs(120),
        service: None,
        body: body.as_object().cloned().unwrap_or_default(),
    }
}

/// The ask of decision 0058's weave, with `question`.
fn ask(question: Question) -> Ask {
    Ask {
        state: "drafting".to_string(),
        model: "writer".to_string(),
        question,
        into: "draft".to_string(),
        usage: Some("spent".to_string()),
    }
}

/// The body a request sends, read back.
fn body(made: &super::Request) -> Result<Value, serde_json::Error> {
    serde_json::from_slice(&made.body)
}

/// **`STOL-ask`.** Decision 0058, point 13, the request it writes: a
/// `POST` to the address as written, its number and limit, `Content-Type`
/// and `Authorization: Bearer <key>` and no other header (decision 0059,
/// point 19), and the body `model`, the system message then the user's,
/// and `"stream": false`.
#[test]
fn stol_ask_the_request_decision_0058_writes() -> Result<(), Box<dyn std::error::Error>> {
    let record = json!({ "id": "i1", "idea": "a lamp that dims itself", "brief": "Draft it in three lines." });
    let made = request(
        7,
        &model(Some("the-key"), json!({})),
        &ask(Question::prompt_after("brief", "idea")),
        &record,
    )?;
    assert_eq!(made.number, 7);
    assert_eq!(made.url, "https://model.example/v1/chat/completions");
    assert_eq!(made.limit, Duration::from_secs(120));
    assert_eq!(
        made.headers,
        [
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Authorization".to_string(), "Bearer the-key".to_string()),
        ]
    );
    assert_eq!(
        body(&made)?,
        json!({
            "model": "gpt-oss",
            "messages": [
                { "role": "system", "content": "Draft it in three lines." },
                { "role": "user", "content": "a lamp that dims itself" }
            ],
            "stream": false
        })
    );
    Ok(())
}

/// **`STOL-ask`.** Decision 0058, point 15: a model with no key is asked
/// with no `Authorization`; and with no `system`, the one message is the
/// user's.
#[test]
fn stol_ask_no_key_no_authorization_and_no_system_one_message()
-> Result<(), Box<dyn std::error::Error>> {
    let made = request(
        1,
        &model(None, json!({})),
        &ask(Question::prompt("idea")),
        &json!({ "idea": "x" }),
    )?;
    assert_eq!(
        made.headers,
        [("Content-Type".to_string(), "application/json".to_string())]
    );
    assert_eq!(
        body(&made)?["messages"],
        json!([{ "role": "user", "content": "x" }])
    );
    Ok(())
}

/// **`STOL-ask`.** Decision 0058, point 5: `messages` names a field whose
/// list is sent as it is, parts and other keys of a message kept.
#[test]
fn stol_ask_messages_are_sent_as_the_record_holds_them() -> Result<(), Box<dyn std::error::Error>> {
    let list = json!([
        { "role": "system", "content": "Be brief." },
        { "role": "user", "content": [{ "type": "text", "text": "hi" }], "name": "p" },
        { "role": "assistant", "content": "hello" },
        { "role": "user", "content": "again" }
    ]);
    let made = request(
        1,
        &model(None, json!({})),
        &ask(Question::messages("chat")),
        &json!({ "chat": list }),
    )?;
    assert_eq!(body(&made)?["messages"], list);
    Ok(())
}

/// **`STOL-ask`.** Decision 0059, point 9: the model's `body` is laid
/// over the body as a JSON Merge Patch (RFC 7396): a member set, an
/// object laid over member by member, a `null` removing what is there.
/// stol writes no token cap of its own (decision 0059, point 12).
#[test]
fn stol_ask_the_models_body_is_laid_over_as_a_merge_patch() -> Result<(), Box<dyn std::error::Error>>
{
    let made = request(
        1,
        &model(
            None,
            json!({
                "max_tokens": 800,
                "reasoning": { "effort": "low" },
                "provider": { "data_collection": "deny", "max_price": { "prompt": 1 } }
            }),
        ),
        &ask(Question::prompt("idea")),
        &json!({ "idea": "x" }),
    )?;
    let sent = body(&made)?;
    assert_eq!(sent["max_tokens"], json!(800));
    assert_eq!(sent["reasoning"], json!({ "effort": "low" }));
    assert_eq!(
        sent["provider"],
        json!({ "data_collection": "deny", "max_price": { "prompt": 1 } })
    );
    assert_eq!(sent["stream"], json!(false));

    let unpatched = request(
        1,
        &model(None, json!({})),
        &ask(Question::prompt("idea")),
        &json!({ "idea": "x" }),
    )?;
    let keys: Vec<String> = body(&unpatched)?
        .as_object()
        .map(|members| members.keys().cloned().collect())
        .unwrap_or_default();
    assert_eq!(keys, ["messages", "model", "stream"]);
    Ok(())
}

/// RFC 7396, section 3's example, and its appendix A's cases where the
/// target or a member is not an object: the merge is the RFC's.
#[test]
fn rfc_7396_the_merge_is_the_rfcs() {
    let patch = |value: Value| value.as_object().cloned().unwrap_or_else(Map::new);
    let target = json!({
        "title": "Goodbye!",
        "author": { "givenName": "John", "familyName": "Doe" },
        "tags": ["example", "sample"],
        "content": "This will be unchanged"
    });
    let given = json!({
        "title": "Hello!",
        "phoneNumber": "+01-123-456-7890",
        "author": { "familyName": null },
        "tags": ["example"]
    });
    assert_eq!(
        super::merged(target, &patch(given)),
        json!({
            "title": "Hello!",
            "author": { "givenName": "John" },
            "tags": ["example"],
            "content": "This will be unchanged",
            "phoneNumber": "+01-123-456-7890"
        })
    );
    assert_eq!(
        super::merged(
            json!({ "a": "foo" }),
            &patch(json!({ "a": { "bb": { "ccc": null } } }))
        ),
        json!({ "a": { "bb": {} } })
    );
    assert_eq!(
        super::merged(json!(["a"]), &patch(json!({ "a": "c" }))),
        json!({ "a": "c" })
    );
}

/// **`STOL-ask`.** Decision 0058, the table's last row and points 5 and 6:
/// a record that does not hold the fields the ask names, in the type they
/// need, makes no request, and says why, for the ask to end `unasked`. R1:
/// `messages` holds at least one message, each with a string `role` and a
/// `content` that is a string or a list of parts.
#[test]
fn stol_ask_a_record_without_the_fields_is_unasked() {
    let unasked = |question: Question, record: Value| {
        request(1, &model(None, json!({})), &ask(question), &record)
            .err()
            .unwrap_or_default()
    };
    let cases = [
        (
            Question::prompt("idea"),
            json!({}),
            r#"the record has no field "idea""#,
        ),
        (
            Question::prompt("idea"),
            json!({ "idea": 3 }),
            r#"the field "idea" does not hold a string"#,
        ),
        (
            Question::prompt_after("brief", "idea"),
            json!({ "idea": "x" }),
            r#"the record has no field "brief""#,
        ),
        (
            Question::prompt_after("brief", "idea"),
            json!({ "idea": "x", "brief": null }),
            r#"the field "brief" does not hold a string"#,
        ),
        (
            Question::messages("chat"),
            json!({}),
            r#"the record has no field "chat""#,
        ),
        (
            Question::messages("chat"),
            json!({ "chat": "hi" }),
            r#"the field "chat" is not a list of messages"#,
        ),
        (
            Question::messages("chat"),
            json!({ "chat": [] }),
            r#"the field "chat" holds no message"#,
        ),
        (
            Question::messages("chat"),
            json!({ "chat": [{ "role": "user", "content": "x" }, { "content": "y" }] }),
            r#"the message 1 of the field "chat" is not an object"#,
        ),
        (
            Question::messages("chat"),
            json!({ "chat": [{ "role": "user", "content": 4 }] }),
            r#"the message 0 of the field "chat" is not an object"#,
        ),
        (
            Question::messages("chat"),
            json!({ "chat": ["hi"] }),
            r#"the message 0 of the field "chat" is not an object"#,
        ),
    ];
    for (question, record, says) in cases {
        let why = unasked(question, record.clone());
        assert!(why.contains(says), "{record}: {why}");
    }
}
