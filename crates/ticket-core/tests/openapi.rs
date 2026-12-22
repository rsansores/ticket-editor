//! The published schema (the `utoipa` feature) against what the crate does.
//!
//! A caller who reads only the OpenAPI document must be able to keep it: every
//! type and field described, every value bounded, every union told apart by its
//! tag — and each of those claims true of the code. So the schema is walked
//! together with a document that sets every field, and every claim is tried:
//! a field the schema requires is one serde refuses to do without, one it calls
//! optional is one serde accepts absent, and every bound it publishes is the
//! bound `TicketDoc::limit_violations` enforces, at the same path. A default it
//! states is the one serde applies, and a field the written form requires is one
//! the document always writes.
#![cfg(feature = "utoipa")]

use serde_json::{json, Value};
use ticket_core::{StrictTicketDoc, TicketDoc, WrittenTicketDoc};
use utoipa::OpenApi;

mod common;
use common::full_doc;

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
    /// What the object declares: a reference, with its own description, when
    /// the property is another component.
    declared: Value,
    /// The schema itself, any reference followed.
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
            declared: property.clone(),
            schema: resolve(spec, property).clone(),
            required: required.contains(&name.as_str()),
        });
        properties(spec, property, held, &below, out);
    }
}

fn all_properties(spec: &Value) -> Vec<Property> {
    properties_of(spec, "TicketDoc")
}

fn properties_of(spec: &Value, document: &str) -> Vec<Property> {
    let mut out = Vec::new();
    properties(
        spec,
        &json!({ "$ref": format!("#/components/schemas/{document}") }),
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

/// The full document without the property at `path`, read and written back:
/// `None` when it cannot be read, else the document and what it holds there.
fn written_without(path: &[Seg]) -> Option<Option<Value>> {
    let (parent, last) = path.split_at(path.len() - 1);
    let Seg::Key(key) = &last[0] else {
        unreachable!("a property ends in its name")
    };
    let mut doc = full_doc();
    get_mut(&mut doc, parent)
        .as_object_mut()
        .expect("an object")
        .remove(key);
    let read: TicketDoc = serde_json::from_value(doc).ok()?;
    let mut written = serde_json::to_value(WrittenTicketDoc(read)).expect("serializes");
    Some(get_mut(&mut written, parent).get(key).cloned())
}

#[test]
fn every_default_is_stated_and_is_the_one_applied() {
    let (mut values, mut sentences) = (0, 0);
    for property in all_properties(&spec()) {
        let at = path_string(&property.path);
        // Required, or left out when unset: there is no default to state.
        let Some(Some(applied)) = written_without(&property.path) else {
            assert_eq!(property.declared.get("default"), None, "{at}");
            continue;
        };
        if property.declared.get("$ref").is_none() {
            assert_eq!(property.declared.get("default"), Some(&applied), "{at}");
            values += 1;
            continue;
        }
        // A reference holds no `default`, so its description says it.
        let description = property.declared["description"].as_str().expect(&at);
        let (_, meaning) = description
            .split_once("Omitted means")
            .unwrap_or_else(|| panic!("{at} does not say what omitting it means"));
        match &applied {
            Value::String(value) => {
                assert!(meaning.contains(&format!("`{value}`")), "{at}: {meaning}")
            }
            Value::Object(value) if value.contains_key("kind") => {
                assert_eq!(applied, json!({ "kind": "threshold", "level": 128 }));
                assert!(meaning.contains("threshold at level 128"), "{at}");
            }
            _ => assert!(meaning.contains("the plain style"), "{at}: {meaning}"),
        }
        sentences += 1;
    }
    assert!(values > 40, "only {values} defaults were tried");
    assert!(sentences > 15, "only {sentences} sentences were tried");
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

/// `value` with every reference to a `suffix` component pointed at the plain one.
fn strip_suffix(value: &mut Value, suffix: &str) {
    match value {
        Value::Object(map) => {
            for v in map.values_mut() {
                if let Some(text) = v.as_str() {
                    if text.starts_with("#/components/schemas/") {
                        *v = json!(text.trim_end_matches(suffix));
                    }
                }
                strip_suffix(v, suffix);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| strip_suffix(v, suffix)),
        _ => {}
    }
}

/// `value` with `edit` applied to every object schema in it.
fn edit_objects(value: &mut Value, edit: &dyn Fn(&mut serde_json::Map<String, Value>)) {
    match value {
        Value::Object(map) => {
            if map.contains_key("properties") {
                edit(map);
            }
            map.values_mut().for_each(|v| edit_objects(v, edit));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| edit_objects(v, edit)),
        _ => {}
    }
}

fn has_additional_properties(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.contains_key("additionalProperties") || map.values().any(has_additional_properties)
        }
        Value::Array(items) => items.iter().any(has_additional_properties),
        _ => false,
    }
}

/// Every object in `value` is closed.
fn all_closed(at: &str, value: &Value) {
    match value {
        Value::Object(map) => {
            if map.contains_key("properties") {
                assert_eq!(map.get("additionalProperties"), Some(&json!(false)), "{at}");
            }
            for (k, v) in map {
                all_closed(&format!("{at}.{k}"), v);
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                all_closed(&format!("{at}[{i}]"), v);
            }
        }
        _ => {}
    }
}

/// A host's request body: the strict form as a field of a derived type.
#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
struct TicketSaveRequest {
    /// The layout to store.
    doc: StrictTicketDoc,
}

#[derive(OpenApi)]
#[openapi(components(schemas(TicketDoc, TicketSaveRequest)))]
struct BothForms;

#[test]
fn the_plain_form_is_open_and_the_strict_form_is_the_same_schema_closed() {
    let spec = serde_json::to_value(BothForms::openapi()).expect("serializes");
    let components = components(&spec);
    assert!(components.contains_key("TicketDocStrict"));
    let mut closed = 0;
    for (name, schema) in components {
        if name == "TicketSaveRequest" {
            assert_eq!(
                schema["properties"]["doc"]["$ref"],
                "#/components/schemas/TicketDocStrict"
            );
            continue;
        }
        let Some(open_name) = name.strip_suffix("Strict") else {
            assert!(!has_additional_properties(schema), "{name} is open");
            continue;
        };
        closed += 1;
        all_closed(name, schema);
        let mut stripped = schema.clone();
        strip_suffix(&mut stripped, "Strict");
        edit_objects(&mut stripped, &|object| {
            object.remove("additionalProperties");
        });
        assert_eq!(&stripped, &components[open_name], "{name}");
    }
    // The document, paper, region, condition, computed, style, number format,
    // the element union and its six kinds, the image-mode union and its two.
    assert_eq!(closed, 17);
}

#[test]
fn the_strict_form_publishes_every_field_strict_reads() {
    let spec = serde_json::to_value(BothForms::openapi()).expect("serializes");
    let mut out = Vec::new();
    properties(
        &spec,
        &json!({ "$ref": "#/components/schemas/TicketDocStrict" }),
        &full_doc(),
        &[],
        &mut out,
    );
    let strict: Vec<String> = out.iter().map(|p| path_string(&p.path)).collect();
    let open: Vec<String> = all_properties(&spec)
        .iter()
        .map(|p| path_string(&p.path))
        .collect();
    assert_eq!(strict, open);
    serde_json::from_value::<StrictTicketDoc>(full_doc()).expect("strict reads them all");
}

/// A host's response body beside its request: the two contracts in one spec.
#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
struct TicketSavedResponse {
    /// The stored layout.
    doc: WrittenTicketDoc,
}

#[derive(OpenApi)]
#[openapi(components(schemas(TicketDoc, TicketSaveRequest, TicketSavedResponse)))]
struct AllForms;

fn all_forms() -> Value {
    serde_json::to_value(AllForms::openapi()).expect("serializes")
}

#[test]
fn the_written_form_requires_exactly_what_is_always_written() {
    let spec = all_forms();
    let mut optional = std::collections::BTreeSet::new();
    for property in properties_of(&spec, "TicketDocWritten") {
        let at = path_string(&property.path);
        // Unreadable without it, or written with its default all the same.
        let always = !matches!(written_without(&property.path), Some(None));
        assert_eq!(
            property.required,
            always,
            "{at}: published {} but it is {} written",
            if property.required {
                "required"
            } else {
                "optional"
            },
            if always { "always" } else { "not always" },
        );
        if !property.required {
            let Some(Seg::Key(name)) = property.path.last() else {
                unreachable!("a property ends in its name")
            };
            optional.insert(name.clone());
        }
    }
    assert_eq!(
        optional.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "condition",
            "date_format",
            "font",
            "max_lines",
            "number",
            "source"
        ]
    );
}

#[test]
fn a_field_the_written_form_requires_says_nothing_of_leaving_it_out() {
    for property in properties_of(&all_forms(), "TicketDocWritten") {
        if !property.required {
            continue;
        }
        let at = path_string(&property.path);
        assert_eq!(property.declared.get("default"), None, "{at}");
        let description = property.declared["description"].as_str().expect(&at);
        assert!(!description.contains("Omitted"), "{at}: {description}");
        assert!(description.ends_with('.'), "{at}: {description}");
    }
}

#[test]
fn the_written_form_is_the_same_schema_but_for_what_is_always_there() {
    let spec = all_forms();
    let components = components(&spec);
    assert_eq!(
        components["TicketSavedResponse"]["properties"]["doc"]["$ref"],
        "#/components/schemas/TicketDocWritten"
    );
    // What the two forms are allowed to differ in.
    let comparable = |schema: &Value| {
        let mut schema = schema.clone();
        edit_objects(&mut schema, &|object| {
            object.remove("required");
            for property in object["properties"].as_object_mut().expect("an object") {
                let property = property.1.as_object_mut().expect("a schema");
                property.remove("default");
                if let Some(Value::String(text)) = property.get_mut("description") {
                    // Sentence by sentence, so one lost with it is a difference.
                    *text = text
                        .replace('\n', " ")
                        .split(". ")
                        .map(|sentence| sentence.trim_end_matches('.'))
                        .filter(|sentence| !sentence.starts_with("Omitted means"))
                        .collect::<Vec<_>>()
                        .join(". ");
                }
            }
        });
        schema
    };
    let mut written = 0;
    for (name, schema) in components {
        let Some(open_name) = name.strip_suffix("Written") else {
            continue;
        };
        written += 1;
        assert!(!has_additional_properties(schema), "{name} is open");
        let mut stripped = schema.clone();
        strip_suffix(&mut stripped, "Written");
        assert_eq!(
            comparable(&stripped),
            comparable(&components[open_name]),
            "{name}"
        );
    }
    assert_eq!(written, 17, "as many as the strict form");
}
