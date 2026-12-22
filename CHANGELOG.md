# Changelog

All four packages (`ticket-core`, `ticket-printable`, `ticket-printable-derive`,
`@ticket-editor/vue`) share one version.

## 0.5.0 — 2026-12-21

A `TicketDoc` can travel through an API as itself: an OpenAPI schema, its
bounds, and editor types that match the schema, so a host needs no mirror of
the document and no mapping layer.

### Added

- `ticket-core`, feature `utoipa`: `utoipa::ToSchema` for every document type,
  named `TicketDoc`, `TicketElement`, `TicketPaper`, …. Every type and field is
  described, every string, number and list is bounded, and the element and
  image-mode unions are `oneOf` with a discriminator that maps each tag to a
  named alternative. An element alternative (`TicketTextElement`, …) carries
  the element's own fields beside its kind's, as the JSON does.
- `ticket-core`, feature `validator`: `validator::Validate` for `TicketDoc`.
  Errors name the field (`elements[3].length`), with the code `range` or
  `length` and the `min` / `max` / `value` params.
- `ticket-core`: `StrictTicketDoc`, a document read refusing any field the
  format does not have, at any depth, with the place named
  (``at `elements[3].mode`: unknown field …``), refusing a key sent twice and
  naming the field a wrong value sits in. It serializes as the document
  and validates as it does; with `utoipa` it publishes the closed schema
  (`TicketDocStrict`, …, every object `additionalProperties: false`). Plain
  `TicketDoc` keeps reading past unknown fields.
- `ticket-core`: `ticket_core::limits`, the bounds as constants, and
  `TicketDoc::limit_violations()`, which checks them without either feature.
  The bounds limit what is stored; they do not change how a document renders.
  A list over its bound is one finding at the list; its items are not checked.
- `ticket-printable`: `#[derive(Printable)]` on unit enums. Each variant prints
  through `Display`; the sample is the first variant or the one marked
  `#[printable(sample)]`.
- `ticket-printable`, feature `chrono`: `to_value_in(&value, &zone)` renders
  every date leaf in a time zone, with the offset in force at each instant.
- `@ticket-editor/vue`: `NUMBER_FORMAT_DEFAULTS` (what an absent number-format
  field prints as; the properties panel shows it).
- `@ticket-editor/vue`: `ElementBase`, `ElementOf<T>`, `FullTicketDoc`, and the
  element kind types (`ImageKind`, `QrKind`, `BarcodeKind`, `MarkerKind`,
  `ImageMode`) are exported.
- CI builds the Rust docs with warnings denied and tests `ticket-printable`
  with every feature.

### Changed (TypeScript)

- `Element` is now a union discriminated by `type` (`ElementBase & ElementKind`)
  instead of one interface with every kind's fields optional. Narrow on
  `el.type` before reading a kind's fields.
- `TicketDoc.version`, `TicketDoc.elements` and the `NumberFormat` fields are
  optional, as they are in the Rust schema. What the editor emits through
  `v-model`, `on-save` and `useTicketEditor`'s `onUpdate` / `onSave` is a
  `FullTicketDoc`, where `version` and `elements` are always present.

Nothing changes in how the editor looks or how a document renders.

### Upgrading

- Rust: no change needed. Enable `utoipa` / `validator` on `ticket-core` to
  serve the document in an API.
- TypeScript: code that read a kind's field from a plain `Element`
  (`el.content`, `el.path`, …) narrows on `el.type` first. Code that relied on
  `doc.elements` being present reads it from the editor's `FullTicketDoc`, or
  writes `doc.elements ?? []`.
