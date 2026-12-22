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
//! JSON has, and the only one that can be published closed. With the `strict`
//! feature every alternative is `additionalProperties: false`, as the derived
//! objects are.
//!
//! The bounds come from [`crate::limits`], the same constants the document is
//! checked against, and `tests/openapi.rs` holds every alternative to the
//! fields serde reads.

use std::borrow::Cow;

#[cfg(feature = "strict")]
use utoipa::openapi::schema::AdditionalProperties;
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
use crate::schema::{Align, Condition, Element, ImageMode, NumberFormat, Style, Symbology};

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
    #[cfg(feature = "strict")]
    {
        object = object.additional_properties(Some(AdditionalProperties::FreeForm(false)));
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
                "Stable id of the element, unique within the document. It does not \
                 change the print.",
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
