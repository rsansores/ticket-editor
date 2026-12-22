//! The published schema (the `utoipa` feature) against what the crate does.
//!
//! A caller who reads only the OpenAPI document must be able to keep it: every
//! type and field described, every value bounded, every union told apart by its
//! tag — and each of those claims true of the code. So the schema is walked
//! together with a document that sets every field, and every claim is tried:
//! a field the schema requires is one serde refuses to do without, one it calls
//! optional is one serde accepts absent, and every bound it publishes is the
//! bound `TicketDoc::limit_violations` enforces, at the same path.
#![cfg(feature = "utoipa")]

use serde_json::{json, Value};
use ticket_core::TicketDoc;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(components(schemas(TicketDoc)))]
struct Api;

fn spec() -> Value {
    serde_json::to_value(Api::openapi()).expect("the spec serializes")
}

fn components(spec: &Value) -> &serde_json::Map<String, Value> {
    spec["components"]["schemas"]
        .as_object()
        .expect("components")
}

/// A document that sets every field the schema has, in every alternative.
fn full_doc() -> Value {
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

#[derive(Clone, Debug)]
enum Seg {
    Key(String),
    Index(usize),
}

fn path_string(path: &[Seg]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            Seg::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(k);
            }
            Seg::Index(i) => out.push_str(&format!("[{i}]")),
        }
    }
    out
}

fn get_mut<'v>(value: &'v mut Value, path: &[Seg]) -> &'v mut Value {
    path.iter().fold(value, |v, seg| match seg {
        Seg::Key(k) => &mut v[k.as_str()],
        Seg::Index(i) => &mut v[*i],
    })
}

/// A property the schema publishes, where the full document holds it.
struct Property {
    path: Vec<Seg>,
    schema: Value,
    required: bool,
}

fn resolve<'s>(spec: &'s Value, schema: &'s Value) -> &'s Value {
    match schema["$ref"].as_str() {
        Some(r) => {
            let name = r.trim_start_matches("#/components/schemas/");
            resolve(spec, &spec["components"]["schemas"][name])
        }
        None => schema,
    }
}

/// Every property `schema` publishes for `value` (and everything under it),
/// with a union resolved by the discriminator to the alternative `value` takes.
fn properties(spec: &Value, schema: &Value, value: &Value, path: &[Seg], out: &mut Vec<Property>) {
    let schema = resolve(spec, schema);
    if let Some(alternatives) = schema["oneOf"].as_array() {
        let tag = schema["discriminator"]["propertyName"]
            .as_str()
            .expect("a union has a discriminator");
        let tag_value = value[tag].as_str().expect("the value carries the tag");
        let target = schema["discriminator"]["mapping"][tag_value]
            .as_str()
            .expect("the mapping names the tag value");
        assert!(alternatives.iter().any(|a| a["$ref"] == target));
        properties(spec, &json!({ "$ref": target }), value, path, out);
        return;
    }
    for part in schema["allOf"].as_array().into_iter().flatten() {
        properties(spec, part, value, path, out);
    }
    if schema["type"] == "array" {
        for (i, item) in value.as_array().expect("an array").iter().enumerate() {
            let mut below = path.to_vec();
            below.push(Seg::Index(i));
            properties(spec, &schema["items"], item, &below, out);
        }
    }
    let required: Vec<&str> = schema["required"]
        .as_array()
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    for (name, property) in schema["properties"].as_object().into_iter().flatten() {
        let mut below = path.to_vec();
        below.push(Seg::Key(name.clone()));
        let held = value
            .get(name)
            .unwrap_or_else(|| panic!("the full document sets {}", path_string(&below)));
        out.push(Property {
            path: below.clone(),
            schema: resolve(spec, property).clone(),
            required: required.contains(&name.as_str()),
        });
        properties(spec, property, held, &below, out);
    }
}

fn all_properties(spec: &Value) -> Vec<Property> {
    let mut out = Vec::new();
    properties(
        spec,
        &json!({ "$ref": "#/components/schemas/TicketDoc" }),
        &full_doc(),
        &[],
        &mut out,
    );
    out
}

/// How the crate answers a document: refused by serde, or the paths
/// `limit_violations` names.
fn answer(doc: Value) -> Result<Vec<String>, String> {
    let doc: TicketDoc = serde_json::from_value(doc).map_err(|e| e.to_string())?;
    Ok(doc
        .limit_violations()
        .iter()
        .map(|v| v.path_string())
        .collect())
}

fn set(path: &[Seg], value: Value) -> Value {
    let mut doc = full_doc();
    *get_mut(&mut doc, path) = value;
    doc
}

fn refused_at(doc: Value, at: &str) -> bool {
    match answer(doc) {
        Err(_) => true,
        Ok(named) => named.iter().any(|n| n == at),
    }
}

#[test]
fn the_full_document_is_within_every_bound() {
    assert_eq!(answer(full_doc()), Ok(Vec::new()));
}

#[test]
fn every_component_is_named_for_the_ticket() {
    let spec = spec();
    for name in components(&spec).keys() {
        assert!(
            name.starts_with("Ticket"),
            "{name}: a host's components share one namespace"
        );
    }
}

#[test]
fn every_type_and_field_is_described() {
    let spec = spec();
    for (name, schema) in components(&spec) {
        assert!(
            schema["description"]
                .as_str()
                .is_some_and(|d| !d.trim().is_empty()),
            "{name} has no description"
        );
    }
    for property in all_properties(&spec) {
        let at = path_string(&property.path);
        let described = property.schema["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty());
        assert!(described, "{at} has no description");
    }
}

#[test]
fn every_description_is_written_for_a_stranger() {
    let text = spec()["components"].to_string();
    for internal in ["::", "serde", "utoipa", "[`", "None", "wasm"] {
        assert!(
            !text.contains(internal),
            "a description mentions `{internal}`"
        );
    }
}

#[test]
fn every_value_is_bounded() {
    for property in all_properties(&spec()) {
        let at = path_string(&property.path);
        let s = &property.schema;
        match s["type"].as_str() {
            Some("string") => assert!(
                s.get("maxLength").is_some() || s.get("enum").is_some(),
                "{at} is a string with no bound"
            ),
            Some("integer") | Some("number") => assert!(
                s.get("minimum").is_some() && s.get("maximum").is_some(),
                "{at} is a number with no range"
            ),
            Some("array") => assert!(s.get("maxItems").is_some(), "{at} is a list with no length"),
            _ => {}
        }
    }
}

#[test]
fn every_union_maps_each_tag_to_a_named_alternative() {
    let spec = spec();
    let mut unions = 0;
    for (name, schema) in components(&spec) {
        let Some(alternatives) = schema["oneOf"].as_array() else {
            continue;
        };
        unions += 1;
        let tag = schema["discriminator"]["propertyName"]
            .as_str()
            .expect(name);
        let mapping = schema["discriminator"]["mapping"].as_object().expect(name);
        assert_eq!(mapping.len(), alternatives.len(), "{name}");
        for (value, target) in mapping {
            assert!(
                alternatives.iter().any(|a| &a["$ref"] == target),
                "{name}: {value}"
            );
            let reference = json!({ "$ref": target });
            let alternative = resolve(&spec, &reference);
            assert_eq!(
                alternative["properties"][tag]["enum"],
                json!([value]),
                "{name}: {value}"
            );
            assert!(
                alternative["required"]
                    .as_array()
                    .expect(name)
                    .contains(&json!(tag)),
                "{name}: the tag is required in {value}"
            );
        }
    }
    assert_eq!(unions, 2, "the element kind and the image mode");
}

#[test]
fn the_schema_publishes_every_field_serde_writes() {
    let spec = spec();
    let published: Vec<String> = all_properties(&spec)
        .iter()
        .map(|p| path_string(&p.path))
        .collect();
    let doc: TicketDoc = serde_json::from_value(full_doc()).expect("parses");
    let written = serde_json::to_value(&doc).expect("serializes");
    let mut leaves = Vec::new();
    fn walk(value: &Value, path: &[Seg], out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    let mut below = path.to_vec();
                    below.push(Seg::Key(k.clone()));
                    out.push(path_string(&below));
                    walk(v, &below, out);
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    let mut below = path.to_vec();
                    below.push(Seg::Index(i));
                    walk(v, &below, out);
                }
            }
            _ => {}
        }
    }
    walk(&written, &[], &mut leaves);
    leaves.sort();
    let mut published_sorted = published.clone();
    published_sorted.sort();
    assert_eq!(leaves, published_sorted);
}

#[test]
fn required_is_what_serde_cannot_do_without() {
    for property in all_properties(&spec()) {
        let at = path_string(&property.path);
        let (parent, last) = property.path.split_at(property.path.len() - 1);
        let Seg::Key(key) = &last[0] else {
            unreachable!()
        };
        let mut doc = full_doc();
        get_mut(&mut doc, parent)
            .as_object_mut()
            .expect("an object")
            .remove(key);
        let parsed = serde_json::from_value::<TicketDoc>(doc);
        assert_eq!(
            parsed.is_err(),
            property.required,
            "{at}: published {} but serde {} it absent",
            if property.required {
                "required"
            } else {
                "optional"
            },
            if parsed.is_err() {
                "refuses"
            } else {
                "accepts"
            },
        );
    }
}

#[test]
fn every_published_bound_is_the_bound_enforced() {
    let mut checked = 0;
    for property in all_properties(&spec()) {
        let at = path_string(&property.path);
        let s = &property.schema;
        let is_int = s["type"] == "integer";
        let number = |v: f64| if is_int { json!(v as i64) } else { json!(v) };
        if let Some(max) = s["maximum"].as_f64() {
            assert_eq!(
                answer(set(&property.path, number(max))),
                Ok(Vec::new()),
                "{at} = {max}"
            );
            assert!(
                refused_at(set(&property.path, number(max + 1.0)), &at),
                "{at} = {max} + 1"
            );
            checked += 1;
        }
        if let Some(min) = s["minimum"].as_f64() {
            assert_eq!(
                answer(set(&property.path, number(min))),
                Ok(Vec::new()),
                "{at} = {min}"
            );
            assert!(
                refused_at(set(&property.path, number(min - 1.0)), &at),
                "{at} = {min} - 1"
            );
            checked += 1;
        }
        if let Some(max) = s["maxLength"].as_u64() {
            // Characters, not bytes: `é` is two bytes and one character.
            let text = |n: u64| json!("é".repeat(n as usize));
            assert_eq!(
                answer(set(&property.path, text(max))),
                Ok(Vec::new()),
                "{at}: {max} chars"
            );
            assert!(
                refused_at(set(&property.path, text(max + 1)), &at),
                "{at}: {max} + 1 chars"
            );
            checked += 1;
        }
        if let Some(min) = s["minLength"].as_u64() {
            let short = json!("x".repeat(min as usize - 1));
            assert!(
                refused_at(set(&property.path, short), &at),
                "{at}: under {min} chars"
            );
            checked += 1;
        }
        if let Some(max) = s["maxItems"].as_u64() {
            let mut doc = full_doc();
            let first = get_mut(&mut doc, &property.path)[0].clone();
            assert!(!first.is_null(), "{at} has an item to repeat");
            let list = |n: u64| Value::Array(vec![first.clone(); n as usize]);
            assert_eq!(
                answer(set(&property.path, list(max))),
                Ok(Vec::new()),
                "{at}: {max} items"
            );
            assert!(
                refused_at(set(&property.path, list(max + 1)), &at),
                "{at}: {max} + 1 items"
            );
            checked += 1;
        }
    }
    assert!(checked > 60, "only {checked} bounds were tried");
}
