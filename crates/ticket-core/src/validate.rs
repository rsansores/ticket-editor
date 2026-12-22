//! `validator::Validate` for [`TicketDoc`] (the `validator` feature).
//!
//! The same check as [`TicketDoc::limit_violations`], shaped as the
//! `validator` crate shapes a derived struct's errors: a field's own errors,
//! a nested object as a struct, a list's items by index. A host that holds the
//! document in its own request type validates it with `#[validate(nested)]`,
//! and a refusal names `doc.elements[3].length` as the body nests it.

use std::borrow::Cow;
use std::collections::BTreeMap;

use validator::{Validate, ValidationError, ValidationErrors, ValidationErrorsKind};

use crate::limits::{LimitViolation, PathSegment, Rule};
use crate::schema::TicketDoc;
use crate::strict::StrictTicketDoc;

impl Validate for TicketDoc {
    fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        for violation in self.limit_violations() {
            insert(&mut errors, &violation.path, error_for(&violation));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

impl Validate for StrictTicketDoc {
    fn validate(&self) -> Result<(), ValidationErrors> {
        self.0.validate()
    }
}

/// The `validator` error for one violation: its code, and the `min` / `max` /
/// `value` parameters the crate's own `range` and `length` rules carry.
fn error_for(violation: &LimitViolation) -> ValidationError {
    let mut error = ValidationError::new(violation.rule.code());
    match violation.rule {
        Rule::Range { min, max, value } => {
            error.add_param(Cow::Borrowed("min"), &min);
            error.add_param(Cow::Borrowed("max"), &max);
            error.add_param(Cow::Borrowed("value"), &value);
        }
        Rule::Length { min, max, length } => {
            if let Some(min) = min {
                error.add_param(Cow::Borrowed("min"), &min);
            }
            error.add_param(Cow::Borrowed("max"), &max);
            error.add_param(Cow::Borrowed("value"), &length);
        }
    }
    error
}

/// File `error` under `path`: `[Field(f)]` is a field error, `[Field(f),
/// Index(i), ..]` an item of a list, `[Field(f), Field(..), ..]` a nested
/// object. A path always starts at a field and an index always follows one.
fn insert(errors: &mut ValidationErrors, path: &[PathSegment], error: ValidationError) {
    let Some((&PathSegment::Field(field), rest)) = path.split_first() else {
        return;
    };
    match rest.split_first() {
        None => errors.add(field, error),
        Some((PathSegment::Index(index), rest)) => {
            let kind = errors
                .errors_mut()
                .entry(Cow::Borrowed(field))
                .or_insert_with(|| ValidationErrorsKind::List(BTreeMap::new()));
            if let ValidationErrorsKind::List(items) = kind {
                let item = items.entry(*index).or_default();
                insert(item, rest, error);
            }
        }
        Some((PathSegment::Field(_), _)) => {
            let kind = errors
                .errors_mut()
                .entry(Cow::Borrowed(field))
                .or_insert_with(|| ValidationErrorsKind::Struct(Box::default()));
            if let ValidationErrorsKind::Struct(inner) = kind {
                insert(inner, rest, error);
            }
        }
    }
}
