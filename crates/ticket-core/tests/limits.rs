//! `TicketDoc::limit_violations`: what it refuses, and how it names it.

use serde_json::{json, Value};
use ticket_core::limits::{self, PathSegment, Rule};
use ticket_core::TicketDoc;

fn doc(value: Value) -> TicketDoc {
    serde_json::from_value(value).expect("a document")
}

fn image(data: String) -> TicketDoc {
    doc(json!({
        "paper": { "width_chars": 48 },
        "elements": [
            { "id": "logo", "row": 0, "col": 0, "type": "image", "data": data, "w": 16, "h": 8 }
        ]
    }))
}

fn named(doc: &TicketDoc) -> Vec<String> {
    doc.limit_violations()
        .iter()
        .map(|v| v.path_string())
        .collect()
}

#[test]
fn a_document_within_its_bounds_has_no_violation() {
    let doc = doc(json!({
        "version": 2,
        "paper": { "width_chars": 32 },
        "elements": [
            { "id": "t", "row": 0, "col": 0, "type": "text", "content": "TOTAL" },
            { "id": "v", "row": 0, "col": 10, "type": "variable", "path": "sale.total", "length": 8 }
        ]
    }));
    assert!(doc.limit_violations().is_empty());
}

/// A 2 MiB logo, base64-encoded, is the largest image the bound is sized for.
#[test]
fn a_two_mebibyte_image_fits_and_one_past_the_bound_does_not() {
    assert!(image("A".repeat(2_796_226)).limit_violations().is_empty());

    let over = image("A".repeat(limits::MAX_IMAGE_DATA as usize + 1));
    let violations = over.limit_violations();
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].path_string(), "elements[0].data");
    assert_eq!(violations[0].rule.code(), "length");
}

#[test]
fn a_violation_names_the_field_as_the_body_nests_it() {
    let doc = doc(json!({
        "paper": { "width_chars": 8 },
        "elements": [
            { "id": "a", "row": 0, "col": 0, "type": "text", "content": "x" },
            { "id": "b", "row": 1, "col": 0, "type": "variable", "path": "x", "length": 0,
              "number": { "decimals": 11 }, "style": { "scale": 5 } }
        ],
        "regions": [
            { "id": "r", "start_row": 0, "end_row": 1, "condition": { "var": "", "op": "is_set" },
              "computed": [{ "name": "n", "formula": "" }] }
        ]
    }));
    assert_eq!(
        named(&doc),
        [
            "paper.width_chars",
            "elements[1].style.scale",
            "elements[1].length",
            "elements[1].number.decimals",
            "regions[0].condition.var",
            "regions[0].computed[0].formula",
        ]
    );
    assert_eq!(
        doc.limit_violations()[1].path,
        [
            PathSegment::Field("elements"),
            PathSegment::Index(1),
            PathSegment::Field("style"),
            PathSegment::Field("scale"),
        ]
    );
}

#[test]
fn a_violation_carries_its_bounds_and_the_value_sent() {
    let doc = doc(json!({ "paper": { "width_chars": 200 } }));
    let violation = &doc.limit_violations()[0];
    assert_eq!(
        violation.rule,
        Rule::Range {
            min: 16.0,
            max: 128.0,
            value: 200.0
        }
    );
    assert_eq!(violation.rule.code(), "range");
    assert_eq!(
        violation.to_string(),
        "paper.width_chars: 200 is outside 16..=128"
    );
}

/// Text is counted in characters, as JSON Schema's `maxLength` counts it.
#[test]
fn text_is_counted_in_characters_not_bytes() {
    let with_id = |n: usize| {
        doc(json!({
            "paper": { "width_chars": 32 },
            "elements": [{ "id": "ñ".repeat(n), "row": 0, "col": 0, "type": "marker", "name": "cut" }]
        }))
    };
    assert!(with_id(limits::MAX_NAME as usize)
        .limit_violations()
        .is_empty());
    let over = with_id(limits::MAX_NAME as usize + 1);
    let violation = &over.limit_violations()[0];
    assert_eq!(
        violation.rule,
        Rule::Length {
            min: Some(1),
            max: 64,
            length: 65
        }
    );
    assert_eq!(
        violation.to_string(),
        "elements[0].id: length 65 is outside 1..=64"
    );
}

#[test]
fn a_list_too_long_is_named_once_at_the_list() {
    let elements: Vec<Value> = (0..=limits::MAX_ELEMENTS)
        .map(|i| json!({ "id": format!("e{i}"), "row": 0, "col": 0, "type": "marker", "name": "cut" }))
        .collect();
    let doc = doc(json!({ "paper": { "width_chars": 32 }, "elements": elements }));
    assert_eq!(named(&doc), ["elements"]);
    assert_eq!(
        doc.limit_violations()[0].to_string(),
        "elements: length 501 is over 500"
    );
}

/// The renderer does not ask for the bounds: a document outside them still
/// parses and renders, clamped where it must be.
#[test]
fn the_bounds_do_not_stop_a_render() {
    let doc = doc(json!({
        "paper": { "width_chars": 8 },
        "elements": [{ "id": "t", "row": 0, "col": 0, "type": "text", "content": "HI", "style": { "scale": 9 } }]
    }));
    assert!(!doc.limit_violations().is_empty());
    assert!(ticket_core::render_png(&doc, &Value::Null).is_ok());
}
