//! What a document writes, whatever it was read from.

use serde_json::json;
use ticket_core::{StrictTicketDoc, TicketDoc, WrittenTicketDoc};

#[test]
fn a_document_writes_its_defaults_out() {
    let doc: TicketDoc = serde_json::from_value(json!({
        "paper": { "width_chars": 32 },
        "regions": [{ "id": "r", "start_row": 0, "end_row": 1 }]
    }))
    .expect("a document may leave out what has a default");

    let written = serde_json::to_value(&doc).expect("serializes");

    assert_eq!(
        written,
        json!({
            "version": 2,
            "paper": {
                "width_chars": 32, "margin_left_chars": 0, "margin_right_chars": 0,
                "margin_top_lines": 0, "margin_bottom_lines": 0, "cell_width_px": 12,
                "cell_height_px": 22, "font_px": 20.0, "min_rows": 0
            },
            "elements": [],
            "regions": [{ "id": "r", "start_row": 0, "end_row": 1, "computed": [] }],
            "computed": []
        })
    );
}

#[test]
fn every_form_writes_the_same_document() {
    let doc: TicketDoc =
        serde_json::from_value(json!({ "paper": { "width_chars": 32 } })).expect("reads");
    let plain = serde_json::to_string(&doc).expect("serializes");
    let strict = StrictTicketDoc::from(doc);

    assert_eq!(serde_json::to_string(&strict).expect("serializes"), plain);
    let written = WrittenTicketDoc::from(strict);
    assert_eq!(serde_json::to_string(&written).expect("serializes"), plain);
    serde_json::from_str::<StrictTicketDoc>(&plain).expect("what is written is read back");
}
