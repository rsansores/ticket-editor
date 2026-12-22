//! The OpenAPI schema of the two tagged unions (the `utoipa` feature).
//!
//! Every other document type derives `ToSchema`. [`Element`] and [`ImageMode`]
//! are written here by hand because the derive publishes a serde-tagged enum of
//! struct variants as anonymous inline objects, and a caller (or a client
//! generator) can only tell the alternatives apart when each one is a named
//! component and a `discriminator` maps every tag value to it. So each
//! alternative is a component (`TicketTextElement`, …, `TicketImageThreshold`,
//! `TicketImageDither`), the union is a `oneOf` of references to them, and the
//! discriminator's mapping names all of them.
//!
//! An element alternative carries the element's own fields (`id`, `row`, …)
//! beside its kind's, rather than an `allOf` of the two: that is the shape the
//! JSON has, and the only one that can be published closed.
//!
//! [`StrictTicketDoc`] publishes the closed form: a copy of every
//! object component under a `…Strict` name (`TicketDocStrict`,
//! `TicketPaperStrict`, …) with `additionalProperties: false`, so an API can
//! carry both forms in one document without their names colliding.
//!
//! [`WrittenTicketDoc`] publishes the written form the same way, under `…Written`
//! names: every field a document always writes is `required`, and says nothing
//! about being omitted.
//!
//! The bounds come from [`crate::limits`], the same constants the document is
//! checked against, and `tests/openapi.rs` holds every alternative to the
//! fields serde reads.

use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use utoipa::openapi::schema::RefBuilder;
use utoipa::openapi::schema::{
    Discriminator, KnownFormat, ObjectBuilder, OneOfBuilder, Schema, SchemaFormat, Type,
};
use utoipa::openapi::{Ref, RefOr};
use utoipa::{PartialSchema, ToSchema};

use crate::limits::{
    BARCODE_HEIGHT, BARCODE_WIDTH, IMAGE_H, IMAGE_W, MAX_CODE_VALUE, MAX_COL, MAX_CONTENT,
    MAX_DATE_FORMAT, MAX_IMAGE_DATA, MAX_LINES, MAX_NAME, MAX_PATH, MAX_ROW, MAX_Y_OFFSET, QR_SIZE,
    VARIABLE_LENGTH,
};
use crate::schema::{
    Align, Condition, Element, ImageMode, NumberFormat, Style, Symbology, TicketDoc,
};
use crate::strict::StrictTicketDoc;
use crate::written::WrittenTicketDoc;

/// A component reference that carries its own description.
fn reference<T: ToSchema>(description: &str) -> RefOr<Schema> {
    RefBuilder::new()
        .ref_location_from_schema_name(T::name())
        .description(Some(description))
        .into()
}

fn text(description: &str, min: Option<u64>, max: u64) -> RefOr<Schema> {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .description(Some(description))
        .min_length(min.map(|m| m as usize))
        .max_length(Some(max as usize))
        .into()
}

fn cells(description: &str, (min, max): (u64, u64)) -> RefOr<Schema> {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Int32)))
        .description(Some(description))
        .minimum(Some(min))
        .maximum(Some(max))
        .into()
}

fn flag(description: &str) -> RefOr<Schema> {
    ObjectBuilder::new()
        .schema_type(Type::Boolean)
        .description(Some(description))
        .default(Some(false.into()))
        .into()
}

/// One alternative of a union: an object whose `tag` property holds `value`,
/// plus its own fields (name, schema, required).
fn alternative(
    description: &str,
    tag: &str,
    value: &str,
    tag_description: &str,
    fields: Vec<(&str, RefOr<Schema>, bool)>,
) -> RefOr<Schema> {
    let mut object = ObjectBuilder::new()
        .schema_type(Type::Object)
        .description(Some(description))
        .property(
            tag,
            ObjectBuilder::new()
                .schema_type(Type::String)
                .description(Some(tag_description))
                .enum_values(Some([value])),
        )
        .required(tag);
    for (name, schema, required) in fields {
        object = object.property(name, schema);
        if required {
            object = object.required(name);
        }
    }
    object.into()
}

/// A `oneOf` of references to `alternatives` (tag value, component name), with
/// a discriminator on `tag` mapping each value to its component.
fn union(description: &str, tag: &str, alternatives: &[(&str, &str)]) -> RefOr<Schema> {
    let mut discriminator = Discriminator::new(tag);
    let mut one_of = OneOfBuilder::new().description(Some(description));
    for (value, name) in alternatives {
        let location = format!("#/components/schemas/{name}");
        discriminator
            .mapping
            .insert((*value).to_string(), location.clone());
        one_of = one_of.item(Ref::new(location));
    }
    one_of.discriminator(Some(discriminator)).into()
}

// ---- Element ----------------------------------------------------------------

const ELEMENT_KINDS: [(&str, &str); 6] = [
    ("text", "TicketTextElement"),
    ("image", "TicketImageElement"),
    ("qr", "TicketQrElement"),
    ("barcode", "TicketBarcodeElement"),
    ("marker", "TicketMarkerElement"),
    ("variable", "TicketVariableElement"),
];

const ELEMENT_TAG: &str =
    "What the element renders: `text`, `image`, `qr`, `barcode`, `marker` or `variable`.";

const FROM_VARIABLE: &str =
    "When true, `value` is a variable path resolved from the data at render time; \
     otherwise it is used literally. Omitted means false.";

/// The fields every element has, whatever its kind.
fn element_fields() -> Vec<(&'static str, RefOr<Schema>, bool)> {
    vec![
        (
            "id",
            text(
                "Id the editor selects the element by. Keep it unique among the \
                 elements; the print does not use it.",
                Some(1),
                MAX_NAME,
            ),
            true,
        ),
        (
            "row",
            cells(
                "Grid row, counted from 0 before the top margin.",
                (0, MAX_ROW),
            ),
            true,
        ),
        (
            "col",
            cells(
                "Grid column, counted from 0 inside the content area; the margins \
                 are added when it renders.",
                (0, MAX_COL),
            ),
            true,
        ),
        (
            "y_offset",
            ObjectBuilder::new()
                .schema_type(Type::Number)
                .format(Some(SchemaFormat::KnownFormat(KnownFormat::Float)))
                .description(Some(
                    "Fine vertical nudge in rows, fractional or negative: it moves the \
                     element's ink without changing its row. Omitted means 0, on the grid.",
                ))
                .minimum(Some(-MAX_Y_OFFSET))
                .maximum(Some(MAX_Y_OFFSET))
                .default(Some(0.0.into()))
                .into(),
            false,
        ),
        (
            "style",
            reference::<Style>("How the element is drawn. Omitted means the plain style."),
            false,
        ),
        (
            "condition",
            reference::<Condition>(
                "Show the element only when this holds. Unlike a conditional band it \
                 does not collapse rows: the element is hidden in place.",
            ),
            false,
        ),
    ]
}

fn element_kind(
    value: &str,
    description: &str,
    fields: Vec<(&str, RefOr<Schema>, bool)>,
) -> RefOr<Schema> {
    let mut all = element_fields();
    all.extend(fields);
    alternative(description, "type", value, ELEMENT_TAG, all)
}

fn element_kinds() -> [RefOr<Schema>; 6] {
    [
        element_kind(
            "text",
            "Literal text that renders as written.",
            vec![(
                "content",
                text("The literal text.", None, MAX_CONTENT),
                true,
            )],
        ),
        element_kind(
            "image",
            "A monochrome image occupying `w × h` character cells: a logo embedded in \
             the document, or an image a variable supplies (a signature). It is scaled \
             to its box and reduced to black and white the way the printer will.",
            vec![
                (
                    "data",
                    text(
                        "The image: base64-encoded PNG bytes (with or without a \
                         `data:image/png;base64,` prefix), or a variable path resolving \
                         to them when `from_variable` is true. An image that cannot be \
                         decoded draws an empty frame.",
                        None,
                        MAX_IMAGE_DATA,
                    ),
                    true,
                ),
                (
                    "from_variable",
                    flag(
                        "When true, `data` is a variable path resolved at render time; \
                         otherwise it holds the image itself. Omitted means false.",
                    ),
                    false,
                ),
                ("w", cells("Width in character cells.", IMAGE_W), true),
                ("h", cells("Height in character cells.", IMAGE_H), true),
                (
                    "mode",
                    reference::<ImageMode>(
                        "How the image is reduced to black and white. Omitted means a \
                         threshold at level 128.",
                    ),
                    false,
                ),
            ],
        ),
        element_kind(
            "qr",
            "A QR code of a literal text or a variable's value, occupying a `size × size` \
             square of character cells.",
            vec![
                (
                    "value",
                    text(
                        "The text to encode, or a variable path.",
                        None,
                        MAX_CODE_VALUE,
                    ),
                    true,
                ),
                ("from_variable", flag(FROM_VARIABLE), false),
                (
                    "size",
                    cells("Side length in character cells.", QR_SIZE),
                    true,
                ),
            ],
        ),
        element_kind(
            "barcode",
            "A linear barcode of a literal text or a variable's value, occupying \
             `width × height` character cells.",
            vec![
                (
                    "value",
                    text(
                        "The text to encode, or a variable path.",
                        None,
                        MAX_CODE_VALUE,
                    ),
                    true,
                ),
                ("from_variable", flag(FROM_VARIABLE), false),
                (
                    "symbology",
                    reference::<Symbology>("The barcode symbology. Omitted means `code128`."),
                    false,
                ),
                (
                    "width",
                    cells("Width in character cells; the bars fill it.", BARCODE_WIDTH),
                    true,
                ),
                (
                    "height",
                    cells("Height in character cells.", BARCODE_HEIGHT),
                    true,
                ),
            ],
        ),
        element_kind(
            "marker",
            "A finishing marker that prints nothing and occupies no cells: the intent to \
             cut, feed, beep or open the cash drawer at this point of the ticket, reported \
             to the print consumer with its row.",
            vec![(
                "name",
                text(
                    "The intent: `cut`, `feed`, `beep` and `drawer` are the standard ones; \
                     a consumer ignores a name it cannot act on.",
                    Some(1),
                    MAX_NAME,
                ),
                true,
            )],
        ),
        element_kind(
            "variable",
            "A value taken from the data at render time, fitted to a reserved width.",
            vec![
                (
                    "path",
                    text(
                        "Dotted path into the data, e.g. `sale.total_amount`; inside a loop \
                         band, relative to the current item.",
                        Some(1),
                        MAX_PATH,
                    ),
                    true,
                ),
                (
                    "length",
                    cells(
                        "Reserved width in characters. A longer value is cut, or wrapped \
                         when `wrap` is true; a shorter one is padded.",
                        VARIABLE_LENGTH,
                    ),
                    true,
                ),
                (
                    "align",
                    reference::<Align>(
                        "How the value sits in its reserved width. Omitted means `left`.",
                    ),
                    false,
                ),
                (
                    "wrap",
                    flag(
                        "When true, a value wider than `length` flows onto more lines and \
                         the content below moves down. Omitted means false.",
                    ),
                    false,
                ),
                (
                    "max_lines",
                    cells(
                        "With `wrap`, the most lines kept; a longer value ends in `…` on \
                         the last one. Omitted means no limit.",
                        MAX_LINES,
                    ),
                    false,
                ),
                (
                    "number",
                    reference::<NumberFormat>(
                        "Print the value as a number with these decimals, rounding and \
                         separators. Takes precedence over `date_format`.",
                    ),
                    false,
                ),
                (
                    "date_format",
                    text(
                        "Print the value as a date in this pattern; `YYYY`, `YY`, `MM`, \
                         `DD`, `HH`, `mm` and `ss` are replaced, anything else is literal \
                         (e.g. `DD/MM/YYYY HH:mm`).",
                        None,
                        MAX_DATE_FORMAT,
                    ),
                    false,
                ),
            ],
        ),
    ]
}

impl PartialSchema for Element {
    fn schema() -> RefOr<Schema> {
        union(
            "A single thing placed on the grid at a row and a column, told apart by \
             its `type`.",
            "type",
            &ELEMENT_KINDS,
        )
    }
}

impl ToSchema for Element {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("TicketElement")
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        for ((_, name), schema) in ELEMENT_KINDS.iter().zip(element_kinds()) {
            schemas.push(((*name).to_string(), schema));
        }
        for (name, schema) in [
            (ImageMode::name(), ImageMode::schema()),
            (Symbology::name(), Symbology::schema()),
            (Align::name(), Align::schema()),
            (NumberFormat::name(), NumberFormat::schema()),
            (Style::name(), Style::schema()),
            (Condition::name(), Condition::schema()),
        ] {
            schemas.push((name.into_owned(), schema));
        }
        ImageMode::schemas(schemas);
        Symbology::schemas(schemas);
        Align::schemas(schemas);
        NumberFormat::schemas(schemas);
        Style::schemas(schemas);
        Condition::schemas(schemas);
    }
}

// ---- ImageMode --------------------------------------------------------------

const IMAGE_MODES: [(&str, &str); 2] = [
    ("threshold", "TicketImageThreshold"),
    ("dither", "TicketImageDither"),
];

const IMAGE_MODE_TAG: &str = "The reduction: `threshold` or `dither`.";

fn image_modes() -> [RefOr<Schema>; 2] {
    [
        alternative(
            "Every pixel darker than `level` becomes black. Crisp for logos and line art.",
            "kind",
            "threshold",
            IMAGE_MODE_TAG,
            vec![(
                "level",
                cells(
                    "Grayscale cutoff: pixels darker than this become black.",
                    (0, 255),
                ),
                true,
            )],
        ),
        alternative(
            "Floyd–Steinberg error diffusion. Better for photographs and gradients.",
            "kind",
            "dither",
            IMAGE_MODE_TAG,
            Vec::new(),
        ),
    ]
}

impl PartialSchema for ImageMode {
    fn schema() -> RefOr<Schema> {
        union(
            "How a colour image is reduced to the black and white a thermal printer \
             prints, told apart by its `kind`.",
            "kind",
            &IMAGE_MODES,
        )
    }
}

impl ToSchema for ImageMode {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("TicketImageMode")
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        for ((_, name), schema) in IMAGE_MODES.iter().zip(image_modes()) {
            schemas.push(((*name).to_string(), schema));
        }
    }
}

// ---- The derived forms: StrictTicketDoc, WrittenTicketDoc ----------------------

const COMPONENTS: &str = "#/components/schemas/";

/// A copy of the document's schema that differs in its objects: each object
/// (and each union of objects) is a component of its own, named as the plain
/// one plus `suffix`, with `edit` applied to it.
struct Form {
    suffix: &'static str,
    edit: fn(&mut Map<String, Value>),
}

/// `TicketPaper` → `TicketPaperStrict`: no field but the published ones.
const STRICT: Form = Form {
    suffix: "Strict",
    edit: close,
};

/// `TicketPaper` → `TicketPaperWritten`: every field always written is required.
const WRITTEN: Form = Form {
    suffix: "Written",
    edit: require_written,
};

impl Form {
    fn name(&self, name: &str) -> String {
        format!("{name}{}", self.suffix)
    }

    /// The document itself in this form.
    fn document(&self) -> RefOr<Schema> {
        let (_, objects) = open_components();
        self.of(&TicketDoc::schema(), &objects)
    }

    /// Every component of the document, its objects in this form.
    fn components(&self) -> Vec<(String, RefOr<Schema>)> {
        let (components, objects) = open_components();
        components
            .into_iter()
            .map(|(name, schema)| {
                if objects.contains(&name) {
                    (self.name(&name), self.of(&schema, &objects))
                } else {
                    (name, schema)
                }
            })
            .collect()
    }

    /// `schema` with every object edited and every reference to one of
    /// `objects` pointed at its copy in this form.
    fn of(&self, schema: &RefOr<Schema>, objects: &BTreeSet<String>) -> RefOr<Schema> {
        let mut json = serde_json::to_value(schema).expect("a schema serializes");
        self.rewrite(&mut json, objects);
        serde_json::from_value(json).expect("an edited schema is a schema")
    }

    fn rewrite(&self, value: &mut Value, objects: &BTreeSet<String>) {
        let rename = |target: &mut Value| {
            let Some(name) = target.as_str().and_then(|t| t.strip_prefix(COMPONENTS)) else {
                return;
            };
            if objects.contains(name) {
                *target = Value::String(format!("{COMPONENTS}{}", self.name(name)));
            }
        };
        match value {
            Value::Object(map) => {
                if map.contains_key("properties") {
                    (self.edit)(map);
                }
                if let Some(target) = map.get_mut("$ref") {
                    rename(target);
                }
                if let Some(mapping) = map
                    .get_mut("discriminator")
                    .and_then(|d| d.get_mut("mapping"))
                    .and_then(Value::as_object_mut)
                {
                    mapping.values_mut().for_each(rename);
                }
                map.values_mut().for_each(|v| self.rewrite(v, objects));
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.rewrite(v, objects)),
            _ => {}
        }
    }
}

/// The components `TicketDoc` publishes, and the names of those that are
/// objects or unions of objects — the ones a derived form differs in.
fn open_components() -> (Vec<(String, RefOr<Schema>)>, BTreeSet<String>) {
    let mut components = vec![(TicketDoc::name().into_owned(), TicketDoc::schema())];
    TicketDoc::schemas(&mut components);
    let objects = components
        .iter()
        .filter(|(_, schema)| {
            let json = serde_json::to_value(schema).expect("a schema serializes");
            json.get("properties").is_some() || json.get("oneOf").is_some()
        })
        .map(|(name, _)| name.clone())
        .collect();
    (components, objects)
}

fn close(object: &mut Map<String, Value>) {
    object.insert("additionalProperties".into(), Value::Bool(false));
}

/// The fields a written document leaves out when they are unset. Every other
/// field is always written. `tests/openapi.rs` holds the list to what serde
/// writes.
const LEFT_OUT_WHEN_UNSET: [&str; 6] = [
    "condition",
    "date_format",
    "font",
    "max_lines",
    "number",
    "source",
];

/// How a description starts the sentence that says what an absent field means.
const OMITTED: &str = "Omitted means";

/// Requires every field that is always written, and drops from it what only an
/// absent field needs: its default, and the sentence that says it in words.
fn require_written(object: &mut Map<String, Value>) {
    let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    let mut required = Vec::new();
    for (name, property) in properties {
        if LEFT_OUT_WHEN_UNSET.contains(&name.as_str()) {
            continue;
        }
        required.push(Value::String(name.clone()));
        let Some(property) = property.as_object_mut() else {
            continue;
        };
        property.remove("default");
        if let Some(Value::String(description)) = property.get_mut("description") {
            *description = without_omitted(description);
        }
    }
    object.insert("required".into(), Value::Array(required));
}

/// `description` without its [`OMITTED`] sentence, wherever it stands.
fn without_omitted(description: &str) -> String {
    let Some((before, rest)) = description.split_once(OMITTED) else {
        return description.to_string();
    };
    // A full stop ends the sentence only before a space: `0.5` holds one too.
    let after = [". ", ".\n"]
        .iter()
        .filter_map(|end| rest.find(end))
        .min()
        .map_or("", |end| &rest[end + 2..]);
    format!("{before}{after}").trim_end().to_string()
}

/// The closed form: the same schema under `…Strict` names, every object
/// `additionalProperties: false`, as [`StrictTicketDoc`] reads it.
impl PartialSchema for StrictTicketDoc {
    fn schema() -> RefOr<Schema> {
        STRICT.document()
    }
}

impl ToSchema for StrictTicketDoc {
    fn name() -> Cow<'static, str> {
        Cow::Owned(STRICT.name(&TicketDoc::name()))
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        schemas.extend(STRICT.components());
    }
}

/// The written form: the same schema under `…Written` names, every field that is
/// always written `required`, as [`WrittenTicketDoc`] serializes.
impl PartialSchema for WrittenTicketDoc {
    fn schema() -> RefOr<Schema> {
        WRITTEN.document()
    }
}

impl ToSchema for WrittenTicketDoc {
    fn name() -> Cow<'static, str> {
        Cow::Owned(WRITTEN.name(&TicketDoc::name()))
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        schemas.extend(WRITTEN.components());
    }
}

#[cfg(test)]
mod tests {
    use super::without_omitted;

    #[test]
    fn only_the_omitted_sentence_is_dropped() {
        for (description, kept) in [
            ("Bold. Omitted means false.", "Bold."),
            ("Bold.\nOmitted means 0.5, on the grid.", "Bold."),
            (
                "Bold. Omitted means 0.5. Prints regular.",
                "Bold. Prints regular.",
            ),
            ("Bold.\nOmitted means `a`.\nOne. Two.", "Bold.\nOne. Two."),
            ("Bold.", "Bold."),
        ] {
            assert_eq!(without_omitted(description), kept);
        }
    }
}
