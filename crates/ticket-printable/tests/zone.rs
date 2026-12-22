//! `to_value_in`: a ticket's instants in the zone it is printed in. Run with
//! `--features chrono`.
#![cfg(all(feature = "chrono", feature = "derive"))]

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::America::{Mexico_City, Tijuana};
use ticket_printable::serde_json::json;
use ticket_printable::{to_value_in, Printable};

fn at(rfc3339: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(rfc3339)
        .expect("an instant")
        .with_timezone(&Utc)
}

#[derive(Printable)]
struct Shift {
    start_date: DateTime<Utc>,
    note: String,
}

#[derive(Printable)]
struct Movement {
    end_date: DateTime<Utc>,
}

#[derive(Printable)]
struct Printed {
    shift: Shift,
    movements: Vec<Movement>,
}

fn printed(start: &str, ends: &[&str]) -> Printed {
    Printed {
        shift: Shift {
            start_date: at(start),
            note: start.into(),
        },
        movements: ends
            .iter()
            .map(|end| Movement { end_date: at(end) })
            .collect(),
    }
}

#[test]
fn every_instant_is_written_in_the_zone_and_text_stays_as_written() {
    let value = to_value_in(
        &printed("2026-11-14T22:18:00Z", &["2026-11-15T03:30:00Z"]),
        &Tijuana,
    );

    assert_eq!(value["shift"]["start_date"], "2026-11-14T14:18:00-08:00");
    assert_eq!(
        value["movements"][0]["end_date"],
        "2026-11-14T19:30:00-08:00"
    );
    assert_eq!(
        value["shift"]["note"], "2026-11-14T22:18:00Z",
        "a text field holding a timestamp is not a date"
    );
}

/// Each instant takes the offset its zone had at that instant: a shift that
/// spans the end of daylight saving prints each line on its own clock.
#[test]
fn each_instant_takes_the_offset_of_its_own_moment() {
    let value = to_value_in(
        &printed(
            "2026-10-31T20:00:00Z",
            &["2026-11-01T08:30:00Z", "2026-11-01T10:30:00Z"],
        ),
        &Tijuana,
    );

    assert_eq!(value["shift"]["start_date"], "2026-10-31T13:00:00-07:00");
    assert_eq!(
        value["movements"][0]["end_date"],
        "2026-11-01T01:30:00-07:00"
    );
    assert_eq!(
        value["movements"][1]["end_date"],
        "2026-11-01T02:30:00-08:00"
    );
}

#[test]
fn the_rest_of_the_projection_is_untouched() {
    let shift = printed("2026-11-14T22:18:00Z", &[]);
    let mut expected = shift.to_value();
    expected["shift"]["start_date"] = json!("2026-11-14T16:18:00-06:00");
    assert_eq!(to_value_in(&shift, &Mexico_City), expected);
}

#[test]
fn a_date_with_no_offset_has_nothing_to_convert() {
    #[derive(Printable)]
    struct Local {
        at: NaiveDateTime,
        on: NaiveDate,
        maybe: Option<DateTime<Utc>>,
    }
    let local = Local {
        at: NaiveDate::from_ymd_opt(2026, 11, 14)
            .and_then(|d| d.and_hms_opt(22, 18, 0))
            .expect("a date"),
        on: NaiveDate::from_ymd_opt(2026, 11, 14).expect("a date"),
        maybe: None,
    };

    assert_eq!(to_value_in(&local, &Tijuana), local.to_value());
}
