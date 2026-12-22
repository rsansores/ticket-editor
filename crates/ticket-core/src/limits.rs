//! The bounds a document is held to when it comes from outside.
//!
//! The renderer itself never refuses a document: it clamps what it must
//! (`scale`, loop sizes, image pixels) and draws the rest. A service that
//! *accepts* documents — an HTTP API saving a template — wants more than that:
//! a request that names the field it refuses, at the place the body nests it,
//! before anything is stored. [`TicketDoc::limit_violations`] is that check, and
//! the `utoipa` feature publishes these same numbers in the OpenAPI schema, so
//! what a caller reads is what the service enforces.
//!
//! Every bound is inclusive. Text lengths count characters (Unicode scalar
//! values), as JSON Schema's `maxLength` does.
//!
//! The derived schema repeats these numbers as literals, because utoipa's
//! `#[schema(maximum = …)]` accepts only a literal; `tests/openapi.rs` holds
//! every published bound to the one enforced here.

use std::fmt;

use crate::schema::{
    Computed, Condition, Element, ElementKind, NumberFormat, Paper, Region, Style, TicketDoc,
    SCHEMA_VERSION,
};

/// Most elements a document may place.
pub const MAX_ELEMENTS: u64 = 500;
/// Most row-bands a document may declare.
pub const MAX_REGIONS: u64 = 100;
/// Most calculated variables a document, or one band, may declare.
pub const MAX_COMPUTED: u64 = 100;

/// Narrowest and widest paper, in character columns.
pub const WIDTH_CHARS: (u64, u64) = (16, 128);
/// Widest paper margin, in columns (left/right) or lines (top/bottom).
pub const MAX_MARGIN: u64 = 64;
/// Smallest and largest character cell side, in pixels.
pub const CELL_PX: (u64, u64) = (1, 128);
/// Smallest and largest glyph size, in pixels.
pub const FONT_PX: (f64, f64) = (1.0, 128.0);
/// Most content lines a document may reserve with `min_rows`.
pub const MAX_MIN_ROWS: u64 = 1000;

/// Highest grid row an element or a band may use.
pub const MAX_ROW: u64 = 10_000;
/// Highest grid column an element may start at.
pub const MAX_COL: u64 = 256;
/// Largest fine vertical nudge, in rows, either way.
pub const MAX_Y_OFFSET: f64 = 10.0;

/// Longest id of an element or a band, and of a font family, a calculated
/// variable or a marker name.
pub const MAX_NAME: u64 = 64;
/// Longest variable path (a variable, a condition, a loop source).
pub const MAX_PATH: u64 = 200;
/// Longest condition operand.
pub const MAX_OPERAND: u64 = 200;
/// Longest formula.
pub const MAX_FORMULA: u64 = 1000;
/// Longest literal text.
pub const MAX_CONTENT: u64 = 2000;
/// Longest QR or barcode value.
pub const MAX_CODE_VALUE: u64 = 1000;
/// Longest embedded image source: a 2 MiB PNG, base64-encoded, with room for
/// its `data:` prefix.
pub const MAX_IMAGE_DATA: u64 = 3_000_000;
/// Longest date pattern.
pub const MAX_DATE_FORMAT: u64 = 64;

/// Widest and tallest image, in cells.
pub const IMAGE_W: (u64, u64) = (1, 200);
/// Tallest image, in cells.
pub const IMAGE_H: (u64, u64) = (1, 256);
/// Smallest and largest QR side, in cells.
pub const QR_SIZE: (u64, u64) = (1, 128);
/// Narrowest and widest barcode, in cells.
pub const BARCODE_WIDTH: (u64, u64) = (1, 200);
/// Shortest and tallest barcode, in cells.
pub const BARCODE_HEIGHT: (u64, u64) = (1, 128);
/// Narrowest and widest reserved variable width, in characters.
pub const VARIABLE_LENGTH: (u64, u64) = (1, 200);
/// Fewest and most lines a wrapped variable may keep.
pub const MAX_LINES: (u64, u64) = (1, 100);
/// Most decimals a number may print.
pub const MAX_DECIMALS: u64 = 10;
/// Smallest and largest text magnification.
pub const SCALE: (u64, u64) = (1, 4);

/// One step of the way into a document: a field, or an item of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathSegment {
    /// A field of an object, by its JSON name.
    Field(&'static str),
    /// An item of a list, by its 0-based index.
    Index(usize),
}

/// The rule a value broke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rule {
    /// A number outside `min..=max`.
    Range {
        /// The least value allowed.
        min: f64,
        /// The greatest value allowed.
        max: f64,
        /// The value that was sent.
        value: f64,
    },
    /// A text (counted in characters) or a list (counted in items) whose
    /// length is outside `min..=max`.
    Length {
        /// The shortest allowed, when there is a least length.
        min: Option<u64>,
        /// The longest allowed.
        max: u64,
        /// The length that was sent.
        length: u64,
    },
}

impl Rule {
    /// The rule's code: `range` or `length` — the names the `validator` crate
    /// gives the same two rules.
    pub fn code(&self) -> &'static str {
        match self {
            Rule::Range { .. } => "range",
            Rule::Length { .. } => "length",
        }
    }
}

/// One value of a document outside its bounds, and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitViolation {
    /// Where the value is, from the document's root:
    /// `[Field("elements"), Index(3), Field("length")]`.
    pub path: Vec<PathSegment>,
    /// The rule it broke.
    pub rule: Rule,
}

impl LimitViolation {
    /// The path as a body nests it: `elements[3].length`.
    pub fn path_string(&self) -> String {
        let mut out = String::new();
        for segment in &self.path {
            match segment {
                PathSegment::Field(name) => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(name);
                }
                PathSegment::Index(i) => {
                    out.push('[');
                    out.push_str(&i.to_string());
                    out.push(']');
                }
            }
        }
        out
    }
}

impl fmt::Display for LimitViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = self.path_string();
        match self.rule {
            Rule::Range { min, max, value } => {
                write!(f, "{at}: {value} is outside {min}..={max}")
            }
            Rule::Length { min, max, length } => match min {
                Some(min) => write!(f, "{at}: length {length} is outside {min}..={max}"),
                None => write!(f, "{at}: length {length} is over {max}"),
            },
        }
    }
}

impl TicketDoc {
    /// Every value of this document outside the bounds in [`crate::limits`],
    /// in document order. Empty when the document is within all of them.
    ///
    /// For a service that accepts documents from outside: the renderer draws
    /// anything, but a request should be refused by name before it is stored.
    /// The `validator` feature implements `validator::Validate` over the same
    /// check; the `utoipa` feature publishes the same bounds.
    ///
    /// A list longer than its bound is one finding, at the list; its items are
    /// not checked.
    pub fn limit_violations(&self) -> Vec<LimitViolation> {
        let mut check = Check::default();
        check.doc(self);
        check.out
    }
}

/// The walk: the path so far and what it found.
#[derive(Default)]
struct Check {
    path: Vec<PathSegment>,
    out: Vec<LimitViolation>,
}

impl Check {
    fn at<F: FnOnce(&mut Self)>(&mut self, segment: PathSegment, f: F) {
        self.path.push(segment);
        f(self);
        self.path.pop();
    }

    fn report(&mut self, field: &'static str, rule: Rule) {
        let mut path = self.path.clone();
        path.push(PathSegment::Field(field));
        self.out.push(LimitViolation { path, rule });
    }

    fn range(&mut self, field: &'static str, value: f64, (min, max): (f64, f64)) {
        // Written so a NaN is outside every range.
        if !(value >= min && value <= max) {
            self.report(field, Rule::Range { min, max, value });
        }
    }

    fn int(&mut self, field: &'static str, value: u64, (min, max): (u64, u64)) {
        if value < min || value > max {
            self.report(
                field,
                Rule::Range {
                    min: min as f64,
                    max: max as f64,
                    value: value as f64,
                },
            );
        }
    }

    fn text(&mut self, field: &'static str, value: &str, min: Option<u64>, max: u64) {
        self.length(field, value.chars().count() as u64, min, max);
    }

    fn length(&mut self, field: &'static str, length: u64, min: Option<u64>, max: u64) {
        if length > max || min.is_some_and(|min| length < min) {
            self.report(field, Rule::Length { min, max, length });
        }
    }

    fn list<T>(
        &mut self,
        field: &'static str,
        items: &[T],
        max: u64,
        mut each: impl FnMut(&mut Self, &T),
    ) {
        // A list over its bound is refused as a whole: its items are not
        // walked, so a hostile list costs nothing, and the `validator` shape
        // (one entry per field) holds the one finding without losing any.
        if items.len() as u64 > max {
            self.length(field, items.len() as u64, None, max);
            return;
        }
        self.at(PathSegment::Field(field), |c| {
            for (i, item) in items.iter().enumerate() {
                c.at(PathSegment::Index(i), |c| each(c, item));
            }
        });
    }

    fn doc(&mut self, doc: &TicketDoc) {
        self.int("version", doc.version.into(), (1, SCHEMA_VERSION.into()));
        self.at(PathSegment::Field("paper"), |c| c.paper(&doc.paper));
        self.list("elements", &doc.elements, MAX_ELEMENTS, Self::element);
        self.list("regions", &doc.regions, MAX_REGIONS, Self::region);
        self.list("computed", &doc.computed, MAX_COMPUTED, Self::computed);
        if let Some(font) = &doc.font {
            self.text("font", font, Some(1), MAX_NAME);
        }
    }

    fn paper(&mut self, paper: &Paper) {
        self.int("width_chars", paper.width_chars.into(), WIDTH_CHARS);
        self.int(
            "margin_left_chars",
            paper.margin_left_chars.into(),
            (0, MAX_MARGIN),
        );
        self.int(
            "margin_right_chars",
            paper.margin_right_chars.into(),
            (0, MAX_MARGIN),
        );
        self.int(
            "margin_top_lines",
            paper.margin_top_lines.into(),
            (0, MAX_MARGIN),
        );
        self.int(
            "margin_bottom_lines",
            paper.margin_bottom_lines.into(),
            (0, MAX_MARGIN),
        );
        self.int("cell_width_px", paper.cell_width_px.into(), CELL_PX);
        self.int("cell_height_px", paper.cell_height_px.into(), CELL_PX);
        self.range("font_px", paper.font_px.into(), FONT_PX);
        self.int("min_rows", paper.min_rows.into(), (0, MAX_MIN_ROWS));
    }

    fn condition(&mut self, condition: &Condition) {
        self.text("var", &condition.var, Some(1), MAX_PATH);
        self.text("value", &condition.value, None, MAX_OPERAND);
    }

    fn computed(&mut self, computed: &Computed) {
        self.text("name", &computed.name, Some(1), MAX_NAME);
        self.text("formula", &computed.formula, Some(1), MAX_FORMULA);
    }

    fn region(&mut self, region: &Region) {
        self.text("id", &region.id, Some(1), MAX_NAME);
        self.int("start_row", region.start_row.into(), (0, MAX_ROW));
        self.int("end_row", region.end_row.into(), (1, MAX_ROW));
        if let Some(source) = &region.source {
            self.text("source", source, Some(1), MAX_PATH);
        }
        if let Some(condition) = &region.condition {
            self.at(PathSegment::Field("condition"), |c| c.condition(condition));
        }
        self.list("computed", &region.computed, MAX_COMPUTED, Self::computed);
    }

    fn style(&mut self, style: &Style) {
        self.int("scale", style.scale.into(), SCALE);
        if let Some(font) = &style.font {
            self.text("font", font, Some(1), MAX_NAME);
        }
    }

    fn number(&mut self, number: &NumberFormat) {
        self.int("decimals", number.decimals.into(), (0, MAX_DECIMALS));
    }

    fn element(&mut self, el: &Element) {
        self.text("id", &el.id, Some(1), MAX_NAME);
        self.int("row", el.row.into(), (0, MAX_ROW));
        self.int("col", el.col.into(), (0, MAX_COL));
        self.range(
            "y_offset",
            el.y_offset.into(),
            (-MAX_Y_OFFSET, MAX_Y_OFFSET),
        );
        self.at(PathSegment::Field("style"), |c| c.style(&el.style));
        if let Some(condition) = &el.condition {
            self.at(PathSegment::Field("condition"), |c| c.condition(condition));
        }
        match &el.kind {
            ElementKind::Text { content } => self.text("content", content, None, MAX_CONTENT),
            // A threshold `level` is a byte: every value it can hold is valid.
            ElementKind::Image { data, w, h, .. } => {
                self.text("data", data, None, MAX_IMAGE_DATA);
                self.int("w", (*w).into(), IMAGE_W);
                self.int("h", (*h).into(), IMAGE_H);
            }
            ElementKind::Qr { value, size, .. } => {
                self.text("value", value, None, MAX_CODE_VALUE);
                self.int("size", (*size).into(), QR_SIZE);
            }
            ElementKind::Barcode {
                value,
                width,
                height,
                ..
            } => {
                self.text("value", value, None, MAX_CODE_VALUE);
                self.int("width", (*width).into(), BARCODE_WIDTH);
                self.int("height", (*height).into(), BARCODE_HEIGHT);
            }
            ElementKind::Marker { name } => self.text("name", name, Some(1), MAX_NAME),
            ElementKind::Variable {
                path,
                length,
                max_lines,
                number,
                date_format,
                ..
            } => {
                self.text("path", path, Some(1), MAX_PATH);
                self.int("length", (*length).into(), VARIABLE_LENGTH);
                if let Some(max_lines) = max_lines {
                    self.int("max_lines", (*max_lines).into(), MAX_LINES);
                }
                if let Some(number) = number {
                    self.at(PathSegment::Field("number"), |c| c.number(number));
                }
                if let Some(date_format) = date_format {
                    self.text("date_format", date_format, None, MAX_DATE_FORMAT);
                }
            }
        }
    }
}
