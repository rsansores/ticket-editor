//! [`StrictTicketDoc`]: a document read with no field it does not have.
//!
//! A [`TicketDoc`] reads past a field it does not know, so a document written
//! by a newer editor still loads and prints. An API that accepts documents
//! from strangers usually wants the opposite: a misspelt or invented field
//! refused, not silently dropped. That choice belongs to the call site, not to
//! the build, so it is a type: a request holds `StrictTicketDoc`, and a
//! renderer elsewhere in the same program keeps reading plain `TicketDoc`.

use std::ops::{Deref, DerefMut};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::schema::TicketDoc;

/// A [`TicketDoc`] that was read refusing every field the format does not have.
///
/// It serializes exactly as the document. Reading it refuses:
///
/// - a value of the wrong type or shape, with serde's message, as
///   ``at `paper.width_chars`: invalid type: …`` (no `at` prefix at the root);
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
        let value = Value::deserialize(deserializer)?;
        let doc = serde_path_to_error::deserialize::<_, TicketDoc>(&value)
            .map_err(|e| D::Error::custom(at(&e.path().to_string(), &e.inner().to_string())))?;
        match unknown_field(&value) {
            Some(refusal) => Err(D::Error::custom(refusal)),
            None => Ok(StrictTicketDoc(doc)),
        }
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
