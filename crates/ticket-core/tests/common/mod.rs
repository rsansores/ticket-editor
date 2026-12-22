//! What more than one test file reads.

use serde_json::{json, Value};

/// A document that sets every field the schema has, in every alternative.
pub fn full_doc() -> Value {
    let base = |id: &str, row: u32| {
        json!({
            "id": id, "row": row, "col": 1, "y_offset": 0.5,
            "style": { "bold": true, "italic": true, "scale": 2, "valign": "top", "font": "mono" },
            "condition": { "var": "sale.total", "op": "gt", "value": "0" }
        })
    };
    let with = |mut base: Value, kind: Value| {
        for (k, v) in kind.as_object().expect("object") {
            base[k] = v.clone();
        }
        base
    };
    json!({
        "version": 2,
        "paper": {
            "width_chars": 48, "margin_left_chars": 1, "margin_right_chars": 1,
            "margin_top_lines": 1, "margin_bottom_lines": 1, "cell_width_px": 12,
            "cell_height_px": 22, "font_px": 20.0, "min_rows": 10
        },
        "elements": [
            with(base("t", 0), json!({ "type": "text", "content": "TOTAL" })),
            with(base("i", 1), json!({
                "type": "image", "data": "iVBORw0KGgo=", "from_variable": false, "w": 4, "h": 2,
                "mode": { "kind": "threshold", "level": 128 }
            })),
            with(base("d", 3), json!({
                "type": "image", "data": "sale.signature", "from_variable": true, "w": 4, "h": 2,
                "mode": { "kind": "dither" }
            })),
            with(base("q", 5), json!({ "type": "qr", "value": "x", "from_variable": false, "size": 4 })),
            with(base("b", 9), json!({
                "type": "barcode", "value": "123", "from_variable": false, "symbology": "code39",
                "width": 20, "height": 2
            })),
            with(base("m", 11), json!({ "type": "marker", "name": "cut" })),
            with(base("v", 12), json!({
                "type": "variable", "path": "sale.total", "length": 10, "align": "right",
                "wrap": true, "max_lines": 2,
                "number": { "decimals": 2, "rounding": "half_even", "thousands": true },
                "date_format": "DD/MM/YYYY"
            })),
        ],
        "regions": [{
            "id": "lines", "start_row": 12, "end_row": 13, "source": "sale.lines",
            "condition": { "var": "sale.lines", "op": "is_set", "value": "" },
            "computed": [{ "name": "amount", "formula": "qty * price" }]
        }],
        "computed": [{ "name": "total", "formula": "sum(sale.lines, amount)" }],
        "font": "mono"
    })
}
