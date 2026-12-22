//! [`StrictTicketDoc`]: a document read with no field it does not have.
//!
//! A [`TicketDoc`] reads past a field it does not know, so a document written
//! by a newer editor still loads and prints. An API that accepts documents
//! from strangers usually wants the opposite: a misspelt or invented field
//! refused, not silently dropped. That choice belongs to the call site, not to
//! the build, so it is a type: a request holds `StrictTicketDoc`, and a
//! renderer elsewhere in the same program keeps reading plain `TicketDoc`.

use std::fmt;
use std::ops::{Deref, DerefMut};

use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Number, Value};

use crate::schema::{Align, ImageMode, NumberFormat, Symbology, TicketDoc};

/// A [`TicketDoc`] that was read refusing every field the format does not have.
///
/// It serializes exactly as the document. Reading it refuses:
///
/// - a value of the wrong type or shape, with serde's message, at the field
///   that holds it, as ``at `paper.width_chars`: invalid type: …`` or
///   ``at `elements[0].content`: invalid type: …`` (no `at` prefix at the
///   root); a required field that is absent is named in the message, at the
///   object that lacks it (``at `elements[0]`: missing field `content` ``);
/// - a key repeated in one object, at any depth, as
///   ``at `paper.width_chars`: duplicate field `width_chars` ``;
/// - a field the format does not have, at any depth, as
///   ``at `elements[3].mode`: unknown field `colour`, expected one of …`` —
///   the object that holds it, then the field.
///
/// A host that reports refusals by field joins the `at` path onto where the
/// document sits in its own body (`doc.elements[3].mode.colour`).
///
/// With the `utoipa` feature it publishes the closed form of the schema
/// (`TicketDocStrict`, every object `additionalProperties: false`); with
/// `validator` it validates as the document does.
///
/// It is a plain type, not a generic wrapper, so a derived OpenAPI schema can
/// hold it as a field (`doc: StrictTicketDoc`).
#[derive(Debug, Clone)]
pub struct StrictTicketDoc(pub TicketDoc);

impl StrictTicketDoc {
    /// The document itself.
    pub fn into_inner(self) -> TicketDoc {
        self.0
    }
}

impl Deref for StrictTicketDoc {
    type Target = TicketDoc;
    fn deref(&self) -> &TicketDoc {
        &self.0
    }
}

impl DerefMut for StrictTicketDoc {
    fn deref_mut(&mut self) -> &mut TicketDoc {
        &mut self.0
    }
}

impl From<TicketDoc> for StrictTicketDoc {
    fn from(doc: TicketDoc) -> Self {
        StrictTicketDoc(doc)
    }
}

impl From<StrictTicketDoc> for TicketDoc {
    fn from(doc: StrictTicketDoc) -> Self {
        doc.0
    }
}

impl Serialize for StrictTicketDoc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StrictTicketDoc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = deserializer.deserialize_any(Buffer {
            path: String::new(),
        })?;
        let doc = serde_path_to_error::deserialize::<_, TicketDoc>(&value).map_err(|e| {
            let path = e.path().to_string();
            D::Error::custom(
                element_field_error(&value, &path)
                    .unwrap_or_else(|| at(&path, &e.inner().to_string())),
            )
        })?;
        match unknown_field(&value) {
            Some(refusal) => Err(D::Error::custom(refusal)),
            None => Ok(StrictTicketDoc(doc)),
        }
    }
}

/// `inner` appended to `outer` as a field path is written: a dot before a
/// field, nothing before an index.
fn join(outer: &str, inner: &str) -> String {
    match (outer.is_empty(), inner.starts_with('[')) {
        _ if inner.is_empty() => outer.to_string(),
        (true, _) => inner.to_string(),
        (false, true) => format!("{outer}{inner}"),
        (false, false) => format!("{outer}.{inner}"),
    }
}

/// Reads the input into a `Value` the way `Value` itself does, except that a
/// key repeated in one object is refused, as a typed read refuses it, rather
/// than the last one silently kept.
struct Buffer {
    path: String,
}

impl<'de> DeserializeSeed<'de> for Buffer {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Buffer {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(Number::from_f64(v).map_or(Value::Null, Value::Number))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_string()))
    }
    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(Buffer {
            path: join(&self.path, &format!("[{}]", items.len())),
        })? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(A::Error::custom(at(
                    &join(&self.path, &key),
                    &format!("duplicate field `{key}`"),
                )));
            }
            let value = map.next_value_seed(Buffer {
                path: join(&self.path, &key),
            })?;
            object.insert(key, value);
        }
        Ok(Value::Object(object))
    }
}

/// Where a wrong value inside an element's kind sits. serde reads an
/// element's kind fields from a buffer (the kind is `flatten`ed and tagged),
/// so its error stops at `elements[i]` without naming the field; each of the
/// kind's fields present is then read alone, as its own type, and the first
/// that fails is named, down into `mode` and `number`.
fn element_field_error(doc: &Value, path: &str) -> Option<String> {
    let index: usize = path
        .strip_prefix("elements[")?
        .strip_suffix(']')?
        .parse()
        .ok()?;
    let element = doc.get("elements")?.get(index)?.as_object()?;
    let kind = element.get("type")?.as_str()?;
    kind_fields(kind).iter().find_map(|&field| {
        let value = element.get(field)?;
        let (below, message) = field_error(field, value)?;
        Some(at(&join(&join(path, field), &below), &message))
    })
}

/// The refusal of `value` as the kind field `field` is typed: the path below
/// the field and serde's message.
fn field_error(field: &str, value: &Value) -> Option<(String, String)> {
    fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Option<(String, String)> {
        serde_path_to_error::deserialize::<_, T>(value)
            .err()
            .map(|e| {
                let below = e.path().to_string();
                let below = if below == "." { String::new() } else { below };
                (below, e.inner().to_string())
            })
    }
    match field {
        "content" | "data" | "value" | "name" | "path" => read::<String>(value),
        "from_variable" | "wrap" => read::<bool>(value),
        "w" | "h" | "size" | "width" | "height" | "length" => read::<u32>(value),
        "max_lines" => read::<Option<u32>>(value),
        "date_format" => read::<Option<String>>(value),
        "symbology" => read::<Symbology>(value),
        "align" => read::<Align>(value),
        "number" => read::<Option<NumberFormat>>(value),
        "mode" => read::<ImageMode>(value).map(|refusal| {
            let threshold = value.get("kind").and_then(Value::as_str) == Some("threshold");
            match value
                .get("level")
                .filter(|_| threshold)
                .and_then(read::<u8>)
            {
                Some((_, message)) => ("level".to_string(), message),
                None => refusal,
            }
        }),
        _ => None,
    }
}

/// `message` raised at `path` below the document; the root has no prefix.
fn at(path: &str, message: &str) -> String {
    if path.is_empty() || path == "." {
        message.to_string()
    } else {
        format!("at `{path}`: {message}")
    }
}

/// The fields every object of the format has, by what the object is.
const DOC: &[&str] = &[
    "version", "paper", "elements", "regions", "computed", "font",
];
const PAPER: &[&str] = &[
    "width_chars",
    "margin_left_chars",
    "margin_right_chars",
    "margin_top_lines",
    "margin_bottom_lines",
    "cell_width_px",
    "cell_height_px",
    "font_px",
    "min_rows",
];
const ELEMENT: &[&str] = &["id", "row", "col", "y_offset", "style", "condition", "type"];
const STYLE: &[&str] = &["bold", "italic", "scale", "valign", "font"];
const CONDITION: &[&str] = &["var", "op", "value"];
const REGION: &[&str] = &[
    "id",
    "start_row",
    "end_row",
    "source",
    "condition",
    "computed",
];
const COMPUTED: &[&str] = &["name", "formula"];
const NUMBER: &[&str] = &["decimals", "rounding", "thousands"];

/// The fields of an element's kind, by its `type`.
fn kind_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "text" => &["content"],
        "image" => &["data", "from_variable", "w", "h", "mode"],
        "qr" => &["value", "from_variable", "size"],
        "barcode" => &["value", "from_variable", "symbology", "width", "height"],
        "marker" => &["name"],
        "variable" => &[
            "path",
            "length",
            "align",
            "wrap",
            "max_lines",
            "number",
            "date_format",
        ],
        _ => &[],
    }
}

/// The fields of an image mode, by its `kind`.
fn mode_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "threshold" => &["kind", "level"],
        _ => &["kind"],
    }
}

/// The first field `doc` holds that the format does not have, as a refusal.
fn unknown_field(doc: &Value) -> Option<String> {
    let mut walk = Walk::default();
    walk.object(doc, DOC, &[]);
    if let Some(paper) = doc.get("paper") {
        walk.at("paper".into(), |w| w.object(paper, PAPER, &[]));
    }
    walk.list(doc, "elements", Walk::element);
    walk.list(doc, "regions", Walk::region);
    walk.list(doc, "computed", |w, item| w.object(item, COMPUTED, &[]));
    walk.found
}

#[derive(Default)]
struct Walk {
    path: Vec<String>,
    found: Option<String>,
}

impl Walk {
    fn at(&mut self, segment: String, f: impl FnOnce(&mut Self)) {
        if self.found.is_some() {
            return;
        }
        self.path.push(segment);
        f(self);
        self.path.pop();
    }

    /// Refuse the first field of `value` in neither `fields` nor `more`.
    fn object(&mut self, value: &Value, fields: &[&str], more: &[&str]) {
        let (Some(map), None) = (value.as_object(), &self.found) else {
            return;
        };
        let known = |key: &str| fields.contains(&key) || more.contains(&key);
        if let Some(key) = map.keys().find(|key| !known(key)) {
            let expected = fields
                .iter()
                .chain(more)
                .map(|f| format!("`{f}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let message = format!("unknown field `{key}`, expected one of {expected}");
            let path = self.path.iter().fold(String::new(), |mut out, segment| {
                if !out.is_empty() && !segment.starts_with('[') {
                    out.push('.');
                }
                out.push_str(segment);
                out
            });
            self.found = Some(at(&path, &message));
        }
    }

    fn element(&mut self, element: &Value) {
        let kind = element.get("type").and_then(Value::as_str).unwrap_or("");
        self.object(element, ELEMENT, kind_fields(kind));
        self.condition_and_style(element);
        if let Some(mode) = element.get("mode") {
            let kind = mode.get("kind").and_then(Value::as_str).unwrap_or("");
            self.at("mode".into(), |w| w.object(mode, mode_fields(kind), &[]));
        }
        if let Some(number) = element.get("number") {
            self.at("number".into(), |w| w.object(number, NUMBER, &[]));
        }
    }

    fn region(&mut self, region: &Value) {
        self.object(region, REGION, &[]);
        self.condition_and_style(region);
        self.list(region, "computed", |w, item| w.object(item, COMPUTED, &[]));
    }

    fn condition_and_style(&mut self, holder: &Value) {
        if let Some(condition) = holder.get("condition") {
            self.at("condition".into(), |w| w.object(condition, CONDITION, &[]));
        }
        if let Some(style) = holder.get("style") {
            self.at("style".into(), |w| w.object(style, STYLE, &[]));
        }
    }

    /// Each item of the list `holder.field`, at `field[i]`.
    fn list(&mut self, holder: &Value, field: &str, mut f: impl FnMut(&mut Self, &Value)) {
        let Some(items) = holder.get(field).and_then(Value::as_array) else {
            return;
        };
        self.at(field.to_string(), |w| {
            for (i, item) in items.iter().enumerate() {
                w.at(format!("[{i}]"), |w| f(w, item));
            }
        });
    }
}
