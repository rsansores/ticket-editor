//! The canonical ticket description schema.
//!
//! This is the source of truth the visual editor reads and writes. It is
//! deliberately a plain data model (serde) so it can be persisted as JSON,
//! diffed, versioned and migrated. The backend later compiles it to an Askama
//! template; the renderer in this crate consumes it directly.
//!
//! Everything is expressed in **character cells**, never raw pixels. A ticket
//! is a fixed-width monospace grid: `paper.width_chars` columns wide, growing
//! downward in whole lines. Reserving space in characters (not pixels) is what
//! guarantees a variable can never overflow its slot and push the layout around
//! when a real value replaces the placeholder — the class of glitch the spec
//! explicitly calls out.

use serde::{Deserialize, Serialize};

/// Current schema version. Bump when the shape changes so persisted documents
/// can be migrated deterministically.
pub const SCHEMA_VERSION: u32 = 2;

/// A complete ticket layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct TicketDoc {
    /// Schema version of this document.
    #[serde(default = "default_version")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 1, maximum = 2))]
    pub version: u32,
    /// Paper / printable-area configuration.
    pub paper: Paper,
    /// Placed elements. Their order does not change the print (every position is
    /// absolute); it is only the stacking order an editor shows them in.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(max_items = 500))]
    pub elements: Vec<Element>,
    /// Row-bands with flow behaviour: loops (repeat per item) and/or conditions
    /// (collapse when false). An element belongs to the band whose rows contain
    /// it.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(max_items = 100))]
    pub regions: Vec<Region>,
    /// Calculated variables: named values derived from other variables (join,
    /// arithmetic, …). Evaluated once before rendering and exposed under the
    /// reserved `calc.` namespace, so a QR / variable / condition references them
    /// by path exactly like host-supplied data. Empty for documents that use none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "utoipa", schema(max_items = 100))]
    pub computed: Vec<Computed>,
    /// Default monospace font family id for the whole ticket. An element's own
    /// `style.font` overrides it; absent means the built-in `"mono"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "utoipa",
        schema(nullable = false, min_length = 1, max_length = 64)
    )]
    pub font: Option<String>,
}

/// A calculated (computed) variable: a named value derived from other variables
/// by a small formula.
///
/// Evaluated once per render, before any element is resolved, and injected into
/// the working data under `calc.<name>`. Everything downstream — a `Variable`
/// element, a `Qr` with `from_variable`, a `Condition`, a loop binding — then
/// resolves it by path with zero special-casing. Because evaluation lives here in
/// `ticket-core`, the wasm preview and the native print agree by construction.
///
/// The `formula` is a small spreadsheet-like expression (see the `expr` module):
/// dotted variable paths, `"text"`/number literals, `+ - * / %`, comparisons and
/// `and`/`or`, and functions incl. aggregates over loop arrays
/// (`sumif(sale.movements, payment == "CASH", qty)`, `count(sale.sales)`). It is
/// parsed and evaluated with strict bounds and no panics, so a hostile document
/// can't misbehave; a formula that fails to parse resolves to blank.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(
    feature = "utoipa",
    derive(utoipa::ToSchema),
    schema(
        as = TicketComputed,
        description = "A calculated variable: a named value derived from other variables by \
                       a small spreadsheet-like formula — dotted variable paths, `\"text\"` \
                       and number literals, `+ - * / %`, comparisons, `and` / `or`, and \
                       functions including aggregates over lists \
                       (`sumif(sale.movements, payment == \"CASH\", qty)`, \
                       `count(sale.sales)`). A formula that fails to parse resolves to blank."
    )
)]
pub struct Computed {
    /// Unique name; the value is exposed at path `calc.<name>` (or `row.<name>`
    /// for a band's row formula).
    #[cfg_attr(feature = "utoipa", schema(min_length = 1, max_length = 64))]
    pub name: String,
    /// The formula evaluated to produce the value.
    #[cfg_attr(feature = "utoipa", schema(min_length = 1, max_length = 1000))]
    pub formula: String,
}

/// A row-band `[start_row, end_row)` (content rows) that changes how the rows it
/// covers flow. A band may repeat (loop) and/or be conditional; combining both
/// gives a loop that only appears when its condition holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketRegion))]
pub struct Region {
    /// Stable id of the band, unique within the document.
    #[cfg_attr(feature = "utoipa", schema(min_length = 1, max_length = 64))]
    pub id: String,
    /// First content row covered (inclusive).
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 10000))]
    pub start_row: u32,
    /// One past the last content row covered (exclusive); `end_row > start_row`.
    #[cfg_attr(feature = "utoipa", schema(minimum = 1, maximum = 10000))]
    pub end_row: u32,
    /// Repeatable array path (e.g. `sale.items`). When set, the band renders
    /// once per item; elements inside resolve their variable paths against the
    /// current item first, then the document root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "utoipa",
        schema(nullable = false, min_length = 1, max_length = 200)
    )]
    pub source: Option<String>,
    /// When set, the whole band (and the rows it occupies) only appears if this
    /// holds; otherwise those rows collapse and content below flows up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(nullable = false))]
    pub condition: Option<Condition>,
    /// Row-scoped formulas, evaluated once per loop iteration (in declaration
    /// order, like the document's `computed`). Values land under `row.<name>`
    /// for elements inside this band — e.g. `line_total = round(qty * price, 2)`
    /// gives every line its own amount column. On a band without a `source`
    /// they evaluate once when the band is shown. `row.*` never resolves
    /// outside its own band.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "utoipa", schema(max_items = 100))]
    pub computed: Vec<Computed>,
}

/// `row.*` names every looping band exposes implicitly (0-based `index`,
/// 1-based `number`, total `count`, and `first`/`last` booleans). A declared
/// [`Region::computed`] entry must not use these names — the editor rejects
/// them at validation time, and the renderer ignores such an entry so the
/// implicit value always wins deterministically.
pub const RESERVED_ROW_NAMES: [&str; 5] = ["index", "number", "count", "first", "last"];

/// The standardized [`ElementKind::Marker`] intent names consumers can map
/// without guessing: paper cut, extra feed, buzzer, cash-drawer kick. Not a
/// closed set — unknown names pass through and are ignored by consumers that
/// can't act on them.
pub const MARKER_NAMES: [&str; 4] = ["cut", "feed", "beep", "drawer"];

/// A simple, non-programmer condition: `<var> <op> [value]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketCondition))]
pub struct Condition {
    /// Variable path — relative to the loop item when inside a loop, else absolute.
    #[cfg_attr(feature = "utoipa", schema(min_length = 1, max_length = 200))]
    pub var: String,
    /// The comparison operator.
    pub op: CondOp,
    /// Comparison operand (ignored by `is_set` / `is_empty`). Compared numerically
    /// when both sides parse as numbers, else as text.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(max_length = 200))]
    pub value: String,
}

/// Condition operators, kept to what a non-programmer reads at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketCondOp))]
#[serde(rename_all = "snake_case")]
pub enum CondOp {
    /// Value is present and non-empty.
    IsSet,
    /// Value is absent or empty.
    IsEmpty,
    /// Equal to the operand.
    Eq,
    /// Not equal to the operand.
    Ne,
    /// Greater than the operand.
    Gt,
    /// Less than the operand.
    Lt,
    /// Greater than or equal to the operand.
    Gte,
    /// Less than or equal to the operand.
    Lte,
}

fn default_version() -> u32 {
    SCHEMA_VERSION
}

/// The physical constraints of the target paper and printer.
///
/// Widths are in characters because the grid is monospace. Pixel density
/// (`cell_width_px` / `cell_height_px`) is what turns the abstract grid into a
/// concrete raster; both the native and wasm renderer read these identical
/// numbers, which is what makes the two outputs byte-for-byte equal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(
    feature = "utoipa",
    derive(utoipa::ToSchema),
    schema(
        as = TicketPaper,
        description = "The paper and printer a ticket is laid out for: a grid of monospace \
                       character cells, its margins, and the pixels of one cell."
    )
)]
pub struct Paper {
    /// Total printable width in character columns (e.g. 32 for 58mm, 48 for 80mm).
    #[cfg_attr(feature = "utoipa", schema(minimum = 16, maximum = 128))]
    pub width_chars: u32,
    /// Columns of unusable margin on the left (printers cannot ink the full width).
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 64))]
    pub margin_left_chars: u32,
    /// Columns of unusable margin on the right.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 64))]
    pub margin_right_chars: u32,
    /// Blank lines reserved at the top.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 64))]
    pub margin_top_lines: u32,
    /// Blank lines reserved at the bottom.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 64))]
    pub margin_bottom_lines: u32,
    /// Pixel width of a single character cell.
    #[serde(default = "default_cell_w")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 1, maximum = 128))]
    pub cell_width_px: u32,
    /// Pixel height of a single character cell (the line height).
    #[serde(default = "default_cell_h")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 1, maximum = 128))]
    pub cell_height_px: u32,
    /// Font size in pixels used to rasterize glyphs inside a cell.
    #[serde(default = "default_font_px")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 1.0, maximum = 128.0))]
    pub font_px: f32,
    /// Minimum number of content lines. The ticket is at least this tall, so
    /// trailing blank lines (e.g. space for a signature or a tear-off) are
    /// preserved even though no element occupies them. The real height is
    /// `max(min_rows, lowest element)`.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 1000))]
    pub min_rows: u32,
}

fn default_cell_w() -> u32 {
    12
}
fn default_cell_h() -> u32 {
    22
}
fn default_font_px() -> f32 {
    20.0
}

impl Paper {
    /// Number of usable content columns after subtracting margins.
    pub fn content_cols(&self) -> u32 {
        self.width_chars
            .saturating_sub(self.margin_left_chars)
            .saturating_sub(self.margin_right_chars)
    }
}

/// A single placed thing on the grid.
///
/// Its OpenAPI schema (the `utoipa` feature) is written by hand in
/// `openapi.rs`: one alternative per kind, each carrying these fields too.
/// With the `strict` feature an unknown field is refused by the kind, since
/// every field this struct does not name is handed to it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Element {
    /// Stable id of the element, unique within the document. It does not change
    /// the print.
    pub id: String,
    /// Grid row (0-based, before the top margin is applied).
    pub row: u32,
    /// Grid column (0-based, within the content area — margins are added by the renderer).
    pub col: u32,
    /// Fine vertical nudge in rows (may be fractional / negative). Shifts the
    /// element's pixels without changing its grid row — for closing or opening a
    /// gap by a fraction of a line. 0 = on the grid.
    #[serde(default)]
    pub y_offset: f32,
    /// What this element renders.
    #[serde(flatten)]
    pub kind: ElementKind,
    /// Visual styling.
    #[serde(default)]
    pub style: Style,
    /// Show this element only when the condition holds. Unlike a conditional
    /// region it does NOT collapse rows — it just hides the element in place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
}

/// The payload of an element. `type`-tagged so JSON reads naturally:
/// `{ "type": "text", "content": "TOTAL" }` or
/// `{ "type": "variable", "path": "sale.total_amount", "length": 8 }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ElementKind {
    /// Literal text that renders as-is.
    Text {
        /// The literal text.
        content: String,
    },
    /// A monochrome image (logo, or a dynamic image like a signature or a plot).
    /// Occupies `w × h` character cells; the renderer scales it to that pixel box
    /// and reduces it to 1-bit black/white the same way the printer will — so the
    /// preview is exactly what prints.
    Image {
        /// The image source. When `from_variable` is false, this is base64-encoded
        /// PNG bytes (with or without a `data:image/png;base64,` prefix), embedded
        /// in the document. When `from_variable` is true, this is a variable path
        /// resolved at render time to the same base64 string (e.g. a per-sale
        /// signature the backend supplies). A missing/undecodable source draws a
        /// placeholder frame rather than failing.
        data: String,
        /// If true, `data` is a variable path resolved from the data; else the
        /// base64 image bytes are used directly.
        #[serde(default)]
        from_variable: bool,
        /// Width in character cells.
        w: u32,
        /// Height in character cells.
        h: u32,
        /// How the image is reduced to black/white.
        #[serde(default)]
        mode: ImageMode,
    },
    /// A QR code generated from a value (a variable path or a literal string).
    /// Occupies a `size × size` square of character cells.
    Qr {
        /// Variable path (when `from_variable`) or literal text to encode.
        value: String,
        /// If true, `value` is resolved from the data; else used literally.
        #[serde(default)]
        from_variable: bool,
        /// Side length in character cells.
        size: u32,
    },
    /// A 1D (linear) barcode generated from a value (a variable path or a literal
    /// string). Occupies `width × height` character cells.
    Barcode {
        /// Variable path (when `from_variable`) or literal text to encode.
        value: String,
        /// If true, `value` is resolved from the data; else used literally.
        #[serde(default)]
        from_variable: bool,
        /// Which barcode symbology to render.
        #[serde(default)]
        symbology: Symbology,
        /// Width in character cells (the bars fill this width).
        width: u32,
        /// Height in character cells.
        height: u32,
    },
    /// A zero-ink finishing marker: pure *intent* (`cut`, `feed`, `beep`,
    /// `drawer`), reported to the consumer with its resolved absolute row via
    /// [`crate::render::RenderOutput::markers`]. Renders nothing and occupies
    /// no cells — only the document knows where a ticket (or a copy) ends, but
    /// only the print consumer knows which command (if any) its printer
    /// honors, so the renderer never emits device bytes. Honors `condition`
    /// and expands inside loop bands like any element (a cut per copy falls
    /// out for free). Unknown names are not an error: a consumer ignores what
    /// it can't do.
    Marker {
        /// The intent name. `cut` / `feed` / `beep` / `drawer` are the
        /// standardized set (see [`MARKER_NAMES`]); any other name passes
        /// through for custom consumers.
        name: String,
    },
    /// A value pulled from the variable tree at render time.
    Variable {
        /// Dotted path into the variables object, e.g. `sale.total_amount`.
        path: String,
        /// Horizontal width in characters. The value is fitted to exactly this
        /// many columns per line, so the layout never shifts. With `wrap` off a
        /// longer value is truncated; with `wrap` on it flows onto more lines,
        /// each still `length` columns wide.
        length: u32,
        /// How the value is placed inside its reserved width (per line).
        #[serde(default)]
        align: Align,
        /// When true, a value wider than `length` flows onto extra lines
        /// (word-aware) instead of being truncated. Content below moves down to
        /// make room (wrapped lines participate in the flow transform).
        #[serde(default)]
        wrap: bool,
        /// With `wrap`, keep at most this many lines; a longer value is cut on
        /// the last kept line with a trailing `…`. `None` = unbounded. Guards
        /// against a 4 KB value producing a metre of paper.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_lines: Option<u32>,
        /// Numeric formatting (decimals, rounding, thousands). Mutually exclusive
        /// with `date_format`; if both are set, `number` wins.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<NumberFormat>,
        /// Date reformatting pattern (e.g. `DD/MM/YYYY HH:mm`). Applied to a value
        /// parsed as an ISO-ish timestamp.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date_format: Option<String>,
    },
}

/// A 1D barcode symbology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketSymbology))]
#[serde(rename_all = "snake_case")]
pub enum Symbology {
    /// Code 128 — dense, encodes the full printable ASCII range (general default).
    #[default]
    Code128,
    /// Code 39 — alphanumeric, widely supported by older/industrial scanners.
    Code39,
    /// EAN-13 — 13-digit retail product codes (12 digits + checksum).
    Ean13,
}

/// How a numeric value is rendered.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketNumberFormat))]
pub struct NumberFormat {
    /// Number of decimal places to keep.
    #[serde(default = "default_decimals")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 0, maximum = 10))]
    pub decimals: u8,
    /// How the last kept digit is rounded.
    #[serde(default)]
    pub rounding: Rounding,
    /// Insert a thousands separator in the integer part.
    #[serde(default)]
    pub thousands: bool,
}

fn default_decimals() -> u8 {
    2
}

/// Rounding strategy for the final decimal. `half_up` is the everyday default;
/// `half_even` (banker's) is what accounting usually wants; `down` truncates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketRounding))]
#[serde(rename_all = "snake_case")]
pub enum Rounding {
    /// Round half away from zero (the everyday default).
    #[default]
    HalfUp,
    /// Round half to even (banker's rounding).
    HalfEven,
    /// Always round up (away from zero).
    Up,
    /// Always round down (toward zero — truncate).
    Down,
}

/// Horizontal alignment of a value within its reserved character width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketAlign))]
#[serde(rename_all = "snake_case")]
pub enum Align {
    /// Left-aligned within the reserved width.
    #[default]
    Left,
    /// Right-aligned within the reserved width.
    Right,
    /// Centered within the reserved width.
    Center,
}

/// How a color image is reduced to 1-bit black/white for a thermal printer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", from = "ImageModeRepr")]
pub enum ImageMode {
    /// Every pixel darker than `level` becomes black. Crisp for logos / line art.
    Threshold {
        /// Grayscale cutoff (0–255): pixels darker than this become black.
        level: u8,
    },
    /// Floyd–Steinberg error diffusion. Better for photos / gradients.
    Dither,
}

impl Default for ImageMode {
    fn default() -> Self {
        ImageMode::Threshold { level: 128 }
    }
}

/// What [`ImageMode`] is read through: `Dither` as a struct variant, so the
/// `strict` feature can refuse an unknown field beside its `kind` too (a unit
/// variant of a tagged enum ignores them).
#[derive(Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ImageModeRepr {
    Threshold { level: u8 },
    Dither {},
}

impl From<ImageModeRepr> for ImageMode {
    fn from(repr: ImageModeRepr) -> Self {
        match repr {
            ImageModeRepr::Threshold { level } => ImageMode::Threshold { level },
            ImageModeRepr::Dither {} => ImageMode::Dither,
        }
    }
}

/// Vertical placement of the glyph within its (possibly magnified) cell block.
/// Only visible when `scale > 1`, where the block is taller than the ink: it
/// controls whether a big title hugs the top, centre, or bottom of its rows —
/// the lever for tightening the gap to an adjacent line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketVAlign))]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    /// Glyph hugs the top of its block.
    Top,
    /// Glyph centered in its block (the default).
    #[default]
    Middle,
    /// Glyph hugs the bottom of its block.
    Bottom,
}

/// Per-element visual styling.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema), schema(as = TicketStyle))]
pub struct Style {
    /// Render with the bold face.
    #[serde(default)]
    pub bold: bool,
    /// Render with the italic (oblique) face.
    #[serde(default)]
    pub italic: bool,
    /// Integer size magnification (1–4), the way thermal printers actually scale
    /// text. A char at scale `s` occupies `s` columns × `s` rows, so the grid
    /// stays exact at any size — no sub-cell fractions to cause overlap glitches.
    #[serde(default = "default_scale")]
    #[cfg_attr(feature = "utoipa", schema(minimum = 1, maximum = 4))]
    pub scale: u8,
    /// Vertical placement of the glyph within its cell block (matters at scale > 1).
    #[serde(default)]
    pub valign: VAlign,
    /// Monospace font family id for this element (e.g. `"jetbrains-mono"`).
    /// Absent falls back to the document's default font, then the built-in
    /// `"mono"`. A family the renderer was not given fails the render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "utoipa",
        schema(nullable = false, min_length = 1, max_length = 64)
    )]
    pub font: Option<String>,
}

fn default_scale() -> u8 {
    1
}

impl Default for Style {
    fn default() -> Self {
        Style {
            bold: false,
            italic: false,
            scale: 1,
            valign: VAlign::Middle,
            font: None,
        }
    }
}

impl Style {
    /// Scale clamped to the supported 1–4 range.
    pub fn scale_clamped(&self) -> u32 {
        self.scale.clamp(1, 4) as u32
    }
}
