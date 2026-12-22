//! A field the document does not have: `TicketDoc` reads past it, and
//! `StrictTicketDoc` refuses it — at every level, naming where it was found.

use serde_json::{json, Value};
use ticket_core::{StrictTicketDoc, TicketDoc};

mod common;
use common::full_doc;

const UNKNOWN: &str = "unexpected";

/// The path of every object in `value`, as a host names it (`elements[3].style`).
fn objects(value: &Value, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            out.push(path.to_string());
            for (key, below) in map {
                let at = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                objects(below, &at, out);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                objects(item, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

fn every_object() -> Vec<String> {
    let mut out = Vec::new();
    objects(&full_doc(), "", &mut out);
    out
}

/// The full document with one unknown field added to the object at `path`.
fn with_unknown(path: &str) -> Value {
    let mut doc = full_doc();
    let mut at = &mut doc;
    for part in path.split('.').filter(|p| !p.is_empty()) {
        let (key, index) = match part.split_once('[') {
            Some((key, rest)) => (key, rest.trim_end_matches(']').parse::<usize>().ok()),
            None => (part, None),
        };
        at = &mut at[key];
        if let Some(i) = index {
            at = &mut at[i];
        }
    }
    at.as_object_mut()
        .expect("an object")
        .insert(UNKNOWN.into(), Value::from(1));
    doc
}

#[test]
fn the_full_document_reaches_every_kind_of_object() {
    let objects = every_object();
    for expected in [
        "",
        "paper",
        "elements[0]",
        "elements[0].style",
        "elements[0].condition",
        "elements[1].mode",
        "elements[2].mode",
        "elements[6].number",
        "regions[0]",
        "regions[0].condition",
        "regions[0].computed[0]",
        "computed[0]",
    ] {
        assert!(objects.iter().any(|o| o == expected), "{expected}");
    }
}

#[test]
fn a_ticket_doc_reads_past_an_unknown_field_at_every_level() {
    for path in every_object() {
        let doc: TicketDoc =
            serde_json::from_value(with_unknown(&path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let written = serde_json::to_string(&doc).expect("serializes");
        assert!(!written.contains(UNKNOWN), "{path}: kept");
    }
}

#[test]
fn strict_reads_every_field_the_format_has_and_writes_the_same_document() {
    let strict: StrictTicketDoc =
        serde_json::from_value(full_doc()).expect("the full document parses");
    let plain: TicketDoc = serde_json::from_value(full_doc()).expect("parses");
    assert_eq!(
        serde_json::to_value(&strict).unwrap(),
        serde_json::to_value(&plain).unwrap()
    );
}

fn strict_refusal(doc: &Value) -> String {
    serde_json::from_value::<StrictTicketDoc>(doc.clone())
        .err()
        .map(|e| e.to_string())
        .unwrap_or_else(|| panic!("accepted: {doc}"))
}

#[test]
fn strict_refuses_an_unknown_field_at_every_level_naming_the_object_that_holds_it() {
    for path in every_object() {
        let refusal = strict_refusal(&with_unknown(&path));
        let expected = if path.is_empty() {
            format!("unknown field `{UNKNOWN}`, expected one of ")
        } else {
            format!("at `{path}`: unknown field `{UNKNOWN}`, expected one of ")
        };
        assert!(refusal.starts_with(&expected), "{path}: {refusal}");
    }
}

#[test]
fn strict_refuses_a_field_of_another_kind() {
    let mut doc = full_doc();
    doc["elements"][0]["path"] = json!("sale.total");
    assert!(strict_refusal(&doc).starts_with("at `elements[0]`: unknown field `path`"));
    let mut doc = full_doc();
    doc["elements"][2]["mode"]["level"] = json!(128);
    assert_eq!(doc["elements"][2]["mode"]["kind"], "dither");
    assert!(strict_refusal(&doc).starts_with("at `elements[2].mode`: unknown field `level`"));
}

#[test]
fn strict_names_where_a_wrong_value_sits() {
    let mut doc = full_doc();
    doc["paper"]["width_chars"] = json!("wide");
    assert!(
        strict_refusal(&doc).starts_with("at `paper.width_chars`: invalid type"),
        "{}",
        strict_refusal(&doc)
    );
    let mut doc = full_doc();
    doc["regions"][0]["computed"][0]["formula"] = json!(3);
    assert!(strict_refusal(&doc).starts_with("at `regions[0].computed[0].formula`: invalid type"));
    let mut doc = full_doc();
    doc.as_object_mut().unwrap().remove("paper");
    assert_eq!(strict_refusal(&doc), "missing field `paper`");
    let mut doc = full_doc();
    doc["elements"][0]
        .as_object_mut()
        .unwrap()
        .remove("content");
    assert_eq!(
        strict_refusal(&doc),
        "at `elements[0]`: missing field `content`"
    );
}

/// Every field of every kind, sent as the wrong type, is named — the kind's
/// own fields included, which serde alone reports at the element.
#[test]
fn strict_names_a_wrong_value_in_every_field_of_every_element() {
    let elements = full_doc()["elements"].as_array().unwrap().clone();
    let mut checked = 0;
    for (i, element) in elements.iter().enumerate() {
        for (field, value) in element.as_object().unwrap() {
            if field == "type" {
                continue;
            }
            let (wrong, at) = match field.as_str() {
                "mode" if value["kind"] == "threshold" => (
                    json!({ "kind": "threshold", "level": [] }),
                    format!("elements[{i}].mode.level"),
                ),
                "number" => (
                    json!({ "decimals": [] }),
                    format!("elements[{i}].number.decimals"),
                ),
                "style" => (json!({ "bold": [] }), format!("elements[{i}].style.bold")),
                "condition" => (
                    json!({ "var": [], "op": "gt" }),
                    format!("elements[{i}].condition.var"),
                ),
                _ => (json!([]), format!("elements[{i}].{field}")),
            };
            let mut doc = full_doc();
            doc["elements"][i][field.as_str()] = wrong;
            let refusal = strict_refusal(&doc);
            assert!(
                refusal.starts_with(&format!("at `{at}`: ")),
                "{at}: {refusal}"
            );
            checked += 1;
        }
    }
    assert!(checked > 40, "only {checked}");
}

/// A key sent twice is refused where it is, as a typed read refuses it.
#[test]
fn strict_refuses_a_repeated_key_at_every_level() {
    let plain = r#"{"version":2,"version":2,"paper":{"width_chars":40}}"#;
    assert!(serde_json::from_str::<TicketDoc>(plain).is_err());
    assert_eq!(
        serde_json::from_str::<StrictTicketDoc>(plain)
            .unwrap_err()
            .to_string(),
        "at `version`: duplicate field `version` at line 1 column 22"
    );
    for path in every_object() {
        let doc = with_unknown(&path).to_string();
        let twice = doc.replacen(
            &format!("\"{UNKNOWN}\":1"),
            &format!("\"{UNKNOWN}\":1,\"{UNKNOWN}\":2"),
            1,
        );
        assert_ne!(doc, twice);
        let refusal = serde_json::from_str::<StrictTicketDoc>(&twice)
            .unwrap_err()
            .to_string();
        let field = if path.is_empty() {
            UNKNOWN.to_string()
        } else {
            format!("{path}.{UNKNOWN}")
        };
        assert!(
            refusal.starts_with(&format!("at `{field}`: duplicate field `{UNKNOWN}`")),
            "{path}: {refusal}"
        );
    }
}

#[test]
fn strict_is_read_inside_a_host_request_at_the_place_the_body_nests_it() {
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct Save {
        doc: StrictTicketDoc,
    }
    let body = json!({ "doc": with_unknown("elements[1].mode") }).to_string();
    let mut reader = serde_json::Deserializer::from_str(&body);
    let refusal = serde_path_to_error::deserialize::<_, Save>(&mut reader)
        .err()
        .expect("refused");
    assert_eq!(refusal.path().to_string(), "doc");
    assert!(refusal
        .inner()
        .to_string()
        .starts_with("at `elements[1].mode`: unknown field `unexpected`"));
}
