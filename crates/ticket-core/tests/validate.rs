//! `validator::Validate` for `TicketDoc` (the `validator` feature), nested in
//! a host's own request type the way a host holds it.
#![cfg(feature = "validator")]

use serde_json::json;
use ticket_core::TicketDoc;
use validator::{Validate, ValidationErrors, ValidationErrorsKind};

#[derive(Validate)]
struct SaveTemplate {
    #[validate(nested)]
    doc: TicketDoc,
}

fn save(doc: serde_json::Value) -> SaveTemplate {
    SaveTemplate {
        doc: serde_json::from_value(doc).expect("a document"),
    }
}

/// `field -> code` for every error, paths as a body nests them.
fn flatten(errors: &ValidationErrors, prefix: &str, out: &mut Vec<(String, String)>) {
    let mut fields: Vec<_> = errors.errors().iter().collect();
    fields.sort_by_key(|(name, _)| name.to_string());
    for (field, kind) in fields {
        let path = if prefix.is_empty() {
            field.to_string()
        } else {
            format!("{prefix}.{field}")
        };
        match kind {
            ValidationErrorsKind::Field(errors) => {
                for e in errors {
                    out.push((path.clone(), e.code.to_string()));
                }
            }
            ValidationErrorsKind::Struct(inner) => flatten(inner, &path, out),
            ValidationErrorsKind::List(items) => {
                for (i, inner) in items {
                    flatten(inner, &format!("{path}[{i}]"), out);
                }
            }
        }
    }
}

#[test]
fn a_document_within_its_bounds_validates() {
    let ok = save(json!({
        "paper": { "width_chars": 48 },
        "elements": [{ "id": "t", "row": 0, "col": 0, "type": "text", "content": "TOTAL" }]
    }));
    assert!(ok.validate().is_ok());
}

#[test]
fn every_violation_is_named_under_the_field_that_holds_the_document() {
    let bad = save(json!({
        "paper": { "width_chars": 8, "cell_width_px": 0 },
        "elements": [
            { "id": "a", "row": 0, "col": 0, "type": "text", "content": "x" },
            { "id": "", "row": 0, "col": 300, "type": "variable", "path": "x", "length": 1,
              "number": { "decimals": 11 } },
            { "id": "c", "row": 0, "col": 0, "type": "qr", "value": "x", "size": 0 }
        ],
        "regions": [{ "id": "r", "start_row": 0, "end_row": 0 }]
    }));
    let errors = bad.validate().expect_err("out of bounds");
    let mut found = Vec::new();
    flatten(&errors, "", &mut found);
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("doc.elements[1].col", "range"),
            ("doc.elements[1].id", "length"),
            ("doc.elements[1].number.decimals", "range"),
            ("doc.elements[2].size", "range"),
            ("doc.paper.cell_width_px", "range"),
            ("doc.paper.width_chars", "range"),
            ("doc.regions[0].end_row", "range"),
        ]
    );
}

#[test]
fn an_error_carries_the_bounds_and_the_value_sent() {
    let bad = save(json!({ "paper": { "width_chars": 8 } }));
    let errors = bad.doc.validate().expect_err("too narrow");
    let ValidationErrorsKind::Struct(paper) = &errors.errors()["paper"] else {
        panic!("paper is a nested object");
    };
    let error = &paper.field_errors()["width_chars"][0];
    assert_eq!(error.params["min"], json!(16.0));
    assert_eq!(error.params["max"], json!(128.0));
    assert_eq!(error.params["value"], json!(8.0));
}

/// `validate` and `limit_violations` name the same paths with the same codes.
fn agree(doc: serde_json::Value) -> usize {
    let doc: TicketDoc = serde_json::from_value(doc).expect("a document");
    let mut expected: Vec<(String, String)> = doc
        .limit_violations()
        .iter()
        .map(|v| (v.path_string(), v.rule.code().to_string()))
        .collect();
    expected.sort();
    let mut validated = Vec::new();
    if let Err(errors) = doc.validate() {
        flatten(&errors, "", &mut validated);
    }
    validated.sort();
    assert_eq!(validated, expected);
    expected.len()
}

#[test]
fn validate_and_limit_violations_agree_when_a_list_is_over_its_bound() {
    let element = json!({ "id": "", "row": 0, "col": 0, "type": "text", "content": "x" });
    let computed = json!({ "name": "", "formula": "1" });
    let region =
        json!({ "id": "", "start_row": 0, "end_row": 1, "computed": vec![computed.clone(); 101] });
    // Over the bound: one finding at the list, its items unchecked.
    let over = json!({
        "paper": { "width_chars": 40 },
        "elements": vec![element.clone(); 501],
        "regions": vec![region.clone(); 101],
        "computed": vec![computed.clone(); 101],
    });
    assert_eq!(agree(over), 3);
    // Within it: every item's own finding, including a band's over-long list.
    let within = json!({
        "paper": { "width_chars": 40 },
        "elements": vec![element; 3],
        "regions": vec![region; 2],
        "computed": vec![computed; 2],
    });
    assert_eq!(agree(within), 3 + 2 * 2 + 2);
}
