//! `#[derive(Printable)]` on an enum whose variants carry no data: a text
//! leaf printed through `Display`.
#![cfg(feature = "derive")]

use std::collections::BTreeMap;
use std::fmt;

use ticket_printable::serde_json::json;
use ticket_printable::{editor_var_types, Printable, VarType};

/// Where a sale's price scheme came from. `Display` writes the variant's name,
/// as `strum::Display` does.
#[derive(Printable)]
enum SchemeSource {
    Customer,
    ReceptionUnit,
    #[printable(sample)]
    Equipment,
}

impl fmt::Display for SchemeSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SchemeSource::Customer => "Customer",
            SchemeSource::ReceptionUnit => "ReceptionUnit",
            SchemeSource::Equipment => "Equipment",
        })
    }
}

/// `Display` decides what prints, not the variant's name.
#[derive(Printable)]
enum Unit {
    Liters,
    Kilograms,
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Unit::Liters => "L",
            Unit::Kilograms => "kg",
        })
    }
}

#[derive(Printable)]
struct Sale {
    source: SchemeSource,
    unit: Option<Unit>,
    units: Vec<Unit>,
}

#[test]
fn the_value_is_the_display_of_the_variant() {
    assert_eq!(
        SchemeSource::ReceptionUnit.to_value(),
        json!("ReceptionUnit")
    );
    assert_eq!(Unit::Kilograms.to_value(), json!("kg"));
}

#[test]
fn the_sample_is_the_marked_variant_or_the_first() {
    assert_eq!(SchemeSource::sample_json(), json!("Equipment"));
    assert_eq!(Unit::sample_json(), json!("L"));
}

#[test]
fn an_enum_is_a_text_leaf_wherever_it_sits() {
    let mut types = BTreeMap::new();
    Sale::var_types("sale.", &mut types);
    assert_eq!(types.get("sale.source"), Some(&VarType::Text));
    assert_eq!(types.get("sale.unit"), Some(&VarType::Text));
    assert_eq!(types.get("sale.units"), Some(&VarType::Text));
    assert_eq!(editor_var_types::<Sale>().len(), 3);

    let sale = Sale {
        source: SchemeSource::Customer,
        unit: None,
        units: vec![Unit::Liters, Unit::Kilograms],
    };
    assert_eq!(
        sale.to_value(),
        json!({ "source": "Customer", "unit": null, "units": ["L", "kg"] })
    );
    assert_eq!(
        Sale::sample_json(),
        json!({ "source": "Equipment", "unit": "L", "units": ["L"] })
    );
}

/// The derive and `printable_display!` project an enum identically.
#[test]
fn the_derive_matches_printable_display() {
    enum ByMacro {
        Liters,
        Kilograms,
    }
    impl fmt::Display for ByMacro {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                ByMacro::Liters => "L",
                ByMacro::Kilograms => "kg",
            })
        }
    }
    ticket_printable::printable_display!(ByMacro => "L");

    assert_eq!(ByMacro::Kilograms.to_value(), Unit::Kilograms.to_value());
    assert_eq!(ByMacro::Liters.to_value(), Unit::Liters.to_value());
    assert_eq!(ByMacro::sample_json(), Unit::sample_json());
    let (mut by_macro, mut derived) = (BTreeMap::new(), BTreeMap::new());
    ByMacro::var_types("m.unit.", &mut by_macro);
    Unit::var_types("m.unit.", &mut derived);
    assert_eq!(by_macro, derived);
}
