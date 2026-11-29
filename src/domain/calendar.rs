// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The calendar of a tournament: its slots grouped by the ISO 8601 week of their date, in
//! Europe/Paris.
//!
//! An ISO week starts on Monday, and week 1 of a year is the week of its first Thursday, so the
//! year of a week can differ from the year of its dates: 2027-01-01 is in 2026-W53. Its text form
//! is `YYYY-Www`, as the `week` query of the calendar takes it.

use core::fmt;
use std::collections::BTreeMap;

use jiff::civil::{Date, ISOWeekDate, Weekday};

use super::civil::two_digits;

/// An ISO 8601 week. Weeks sort in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct IsoWeek {
    year: i16,
    week: i8,
}

impl IsoWeek {
    /// The week of a date.
    pub(crate) fn of(date: Date) -> Self {
        let iso = date.iso_week_date();
        Self {
            year: iso.year(),
            week: iso.week(),
        }
    }

    /// `YYYY-Www`: four ASCII digits, `-W`, and two digits naming a week that the year has, from
    /// 01 to 52, or 53 in a year of 53 weeks. Any other form is `None`.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        if bytes.len() != 8 || bytes[4] != b'-' || bytes[5] != b'W' {
            return None;
        }
        let year = s.get(0..4)?;
        if !year.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let year: i16 = year.parse().ok()?;
        let week = two_digits(bytes, 6)?;
        // jiff refuses week 0, a week past 53, and week 53 of a year of 52 weeks.
        ISOWeekDate::new(year, week, Weekday::Monday).ok()?;
        Some(Self { year, week })
    }

    /// Its first and last dates: Monday, and Sunday or the last date jiff represents, 9999-12-31,
    /// a Friday.
    pub(crate) fn dates(self) -> (Date, Date) {
        let day = |weekday| ISOWeekDate::new(self.year, self.week, weekday).map(ISOWeekDate::date);
        (
            day(Weekday::Monday).unwrap_or(Date::MIN),
            day(Weekday::Sunday).unwrap_or(Date::MAX),
        )
    }
}

impl fmt::Display for IsoWeek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.week)
    }
}

/// `items` grouped by the ISO week of their `date`: weeks in time, each keeping the order of its
/// items.
pub(crate) fn by_week<T>(
    items: impl IntoIterator<Item = T>,
    date: impl Fn(&T) -> Date,
) -> Vec<(IsoWeek, Vec<T>)> {
    let mut weeks: BTreeMap<IsoWeek, Vec<T>> = BTreeMap::new();
    for item in items {
        weeks
            .entry(IsoWeek::of(date(&item)))
            .or_default()
            .push(item);
    }
    weeks.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};

    use super::{IsoWeek, by_week};

    fn week(s: &str) -> IsoWeek {
        IsoWeek::parse(s).expect("should be an ISO week")
    }

    #[test]
    fn a_date_belongs_to_the_iso_week_of_its_thursday() {
        for (day, expected, why) in [
            (date(2027, 4, 10), "2027-W14", "a Saturday of spring"),
            (date(2027, 4, 5), "2027-W14", "its Monday"),
            (date(2027, 4, 11), "2027-W14", "its Sunday"),
            (date(2027, 4, 12), "2027-W15", "the next Monday"),
            (date(2026, 12, 28), "2026-W53", "2026 has 53 weeks"),
            (
                date(2027, 1, 1),
                "2026-W53",
                "a Friday of 2027 in the last week of 2026",
            ),
            (date(2027, 1, 3), "2026-W53", "the last day of 2026-W53"),
            (date(2027, 1, 4), "2027-W01", "the first Monday of 2027-W01"),
            (
                date(2024, 12, 30),
                "2025-W01",
                "a Monday of 2024 in the first week of 2025",
            ),
        ] {
            assert_eq!(IsoWeek::of(day).to_string(), expected, "{day}: {why}");
        }
    }

    #[test]
    fn a_week_is_yyyy_www_and_one_that_its_year_has() {
        for valid in [
            "2027-W14", "2027-W01", "2027-W52", "2026-W53", "0001-W01", "9999-W52",
        ] {
            assert_eq!(week(valid).to_string(), valid, "{valid} round trips");
        }
        for invalid in [
            "2027-W53",
            "2027-W00",
            "2027-W54",
            "2027-W99",
            "2027-w14",
            "2027W14",
            "2027-W1",
            "2027-W014",
            "2027-14",
            "27-W14",
            "+027-W14",
            "2027-W14-6",
            "2027-Wx4",
            "２０２７-W14",
            "",
        ] {
            assert_eq!(
                IsoWeek::parse(invalid),
                None,
                "{invalid:?} is not an ISO week"
            );
        }
    }

    #[test]
    fn a_week_runs_from_monday_to_sunday() {
        assert_eq!(
            week("2027-W14").dates(),
            (date(2027, 4, 5), date(2027, 4, 11)),
            "a week within a year"
        );
        assert_eq!(
            week("2026-W53").dates(),
            (date(2026, 12, 28), date(2027, 1, 3)),
            "a week across two years"
        );
        assert_eq!(
            week("9999-W52").dates(),
            (date(9999, 12, 27), Date::MAX),
            "the last week ends on the last date jiff represents"
        );
        assert_eq!(
            IsoWeek::of(date(2027, 4, 10)),
            week("2027-W14"),
            "parse and of agree"
        );
    }

    #[test]
    fn items_group_by_week_in_time() {
        let items = [
            (date(2027, 4, 12), "c"),
            (date(2027, 4, 10), "a"),
            (date(2027, 1, 1), "z"),
            (date(2027, 4, 11), "b"),
        ];
        let grouped: Vec<(String, Vec<&str>)> = by_week(items, |item| item.0)
            .into_iter()
            .map(|(week, items)| (week.to_string(), items.iter().map(|item| item.1).collect()))
            .collect();
        assert_eq!(
            grouped,
            [
                ("2026-W53".to_owned(), vec!["z"]),
                ("2027-W14".to_owned(), vec!["a", "b"]),
                ("2027-W15".to_owned(), vec!["c"]),
            ],
            "weeks in time, items in their order within a week"
        );
        assert!(
            by_week(Vec::<(Date, &str)>::new(), |item| item.0).is_empty(),
            "no item, no week"
        );
    }
}
