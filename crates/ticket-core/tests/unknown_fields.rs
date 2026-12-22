//! A field the document does not have: ignored by default, refused with the
//! `strict` feature — at every level, with the place it was found.

use serde_json::Value;
use ticket_core::TicketDoc;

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

#[cfg(not(feature = "strict"))]
#[test]
fn by_default_an_unknown_field_is_ignored_at_every_level() {
    for path in every_object() {
        let doc: TicketDoc =
            serde_json::from_value(with_unknown(&path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let written = serde_json::to_string(&doc).expect("serializes");
        assert!(!written.contains(UNKNOWN), "{path}: kept");
    }
}

#[cfg(feature = "strict")]
#[test]
fn strict_still_reads_every_field_the_document_has() {
    serde_json::from_value::<TicketDoc>(full_doc()).expect("the full document parses");
}

/// Refused at every level, and the refusal says where: the path serde reports
/// is the unknown field's own — except on an element and inside its kind's
/// fields (an image's `mode`, a variable's `number`), which are read after the
/// element is buffered, so the path stops at the element and the field is
/// named in the message.
#[cfg(feature = "strict")]
#[test]
fn strict_refuses_an_unknown_field_at_every_level_and_says_where() {
    for path in every_object() {
        let json = with_unknown(&path).to_string();
        let mut reader = serde_json::Deserializer::from_str(&json);
        let refusal = serde_path_to_error::deserialize::<_, TicketDoc>(&mut reader)
            .err()
            .unwrap_or_else(|| panic!("{path}: accepted"));
        assert!(
            refusal
                .inner()
                .to_string()
                .starts_with(&format!("unknown field `{UNKNOWN}`")),
            "{path}: {}",
            refusal.inner()
        );
        let field = if path.is_empty() {
            UNKNOWN.to_string()
        } else {
            format!("{path}.{UNKNOWN}")
        };
        let reported = refusal.path().to_string();
        let element = path
            .find(']')
            .filter(|_| path.starts_with("elements["))
            .map(|end| &path[..=end]);
        let at_the_element = element.is_some_and(|e| reported == e);
        assert!(
            reported == field || at_the_element,
            "{path}: reported at {reported}"
        );
    }
}

#[cfg(feature = "strict")]
#[test]
fn strict_refuses_an_unknown_field_beside_a_mode_without_fields() {
    let mut doc = full_doc();
    doc["elements"][2]["mode"]["unexpected"] = Value::from(1);
    assert_eq!(doc["elements"][2]["mode"]["kind"], "dither");
    assert!(serde_json::from_value::<TicketDoc>(doc).is_err());
}
