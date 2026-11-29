// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The slots of the courts of a tournament, and the placement of a match on a slot.
//!
//! A slot is a court at a civil date and a time of day, in Europe/Paris. Its public key is the
//! number of its court (its place in the courts of the tournament, from 1), its date
//! `YYYY-MM-DD` and its time `HH:MM`. Slots stay civil: txapela never turns them into instants.
//!
//! The organizer defines slots once the tournament has left draft, when its courts no longer
//! change: in bulk ([`Definition`]), or one at a time. A slot holds one match at most, and a slot
//! that holds a match is not removed. Matches are placed, moved and removed from their slot while
//! the tournament is `pools`. Team unavailability and conflicts come with #21: two matches of a
//! team at the same date and time, on two courts, are accepted.

use core::fmt;

use jiff::civil::{Date, Weekday};
use serde::Deserialize;

use super::civil::two_digits;
use super::pool::PoolName;
use super::rule::{Invalid, invalid};
use super::slug::Slug;
use super::status::{NotInPools, Status};

/// The most slots one definition writes, in one statement: a larger calendar is defined in
/// several requests.
pub(crate) const MAX_SLOTS: usize = 1000;

/// A time of day, `HH:MM` from 00:00 to 23:59, in Europe/Paris. Ordered through the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TimeOfDay {
    hour: i8,
    minute: i8,
}

impl TimeOfDay {
    /// `HH:MM`, two ASCII digits each. Any other form, or a time past 23:59, is `None`.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        if bytes.len() != 5 || bytes[2] != b':' {
            return None;
        }
        let hour = two_digits(bytes, 0)?;
        let minute = two_digits(bytes, 3)?;
        (hour < 24 && minute < 60).then_some(Self { hour, minute })
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// A day of the week, as a definition of slots names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(crate) enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Day {
    fn weekday(self) -> Weekday {
        match self {
            Self::Monday => Weekday::Monday,
            Self::Tuesday => Weekday::Tuesday,
            Self::Wednesday => Weekday::Wednesday,
            Self::Thursday => Weekday::Thursday,
            Self::Friday => Weekday::Friday,
            Self::Saturday => Weekday::Saturday,
            Self::Sunday => Weekday::Sunday,
        }
    }
}

/// The public key of a slot: a court of the tournament, a civil date and a time of day. Slots
/// sort as the calendar lists them: by date, then time, then court.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Slot {
    pub(crate) date: Date,
    pub(crate) time: TimeOfDay,
    /// The number of its court: its place in the courts of the tournament, from 1.
    pub(crate) court: i64,
}

/// The name of the court of a number, its place in `courts` from 1: `None` when the tournament
/// has no such court.
pub(crate) fn court_name(courts: &[String], number: i64) -> Option<&str> {
    let index = usize::try_from(number.checked_sub(1)?).ok()?;
    courts.get(index).map(String::as_str)
}

/// The match a slot holds: its series, its pool and its number within the pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) series: Slug,
    pub(crate) pool: PoolName,
    pub(crate) number: i64,
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "match {} of pool {} of series {}",
            self.number,
            self.pool,
            self.series.as_str()
        )
    }
}

/// What a slot holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Occupancy {
    Free,
    Holds(Held),
}

/// A slot written while the tournament is a draft, whose courts can still change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StillADraft;

impl fmt::Display for StillADraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "status: slots are defined once the tournament has left draft, when its courts no \
             longer change",
        )
    }
}

impl std::error::Error for StillADraft {}

/// A slot that holds a match: it is not removed, and no other match goes on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotTaken(pub(crate) Held);

impl fmt::Display for SlotTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "slot: holds {}", self.0)
    }
}

impl std::error::Error for SlotTaken {}

/// A write of the slots, or a placement, that the tournament or the slot forbid, or that breaks
/// a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SlotError {
    /// The tournament is a draft: slots wait for its courts to be final.
    StillADraft(StillADraft),
    /// A placement while the tournament is not in its pools.
    NotInPools(NotInPools),
    /// The request breaks a rule.
    Invalid(Invalid),
    /// The slot holds a match.
    Taken(SlotTaken),
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StillADraft(error) => error.fmt(f),
            Self::NotInPools(error) => error.fmt(f),
            Self::Invalid(error) => error.fmt(f),
            Self::Taken(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SlotError {}

impl From<StillADraft> for SlotError {
    fn from(error: StillADraft) -> Self {
        Self::StillADraft(error)
    }
}

impl From<NotInPools> for SlotError {
    fn from(error: NotInPools) -> Self {
        Self::NotInPools(error)
    }
}

impl From<Invalid> for SlotError {
    fn from(error: Invalid) -> Self {
        Self::Invalid(error)
    }
}

impl From<SlotTaken> for SlotError {
    fn from(error: SlotTaken) -> Self {
        Self::Taken(error)
    }
}

/// Checks that the slots of a tournament can be defined, added or removed: once it has left
/// draft. Its status never goes back to draft, so a check that passes stays true.
pub(crate) fn check_not_draft(status: Status) -> Result<(), StillADraft> {
    if status == Status::Draft {
        Err(StillADraft)
    } else {
        Ok(())
    }
}

/// Checks that a slot can be removed: it holds no match.
pub(crate) fn check_removal(occupancy: &Occupancy) -> Result<(), SlotTaken> {
    match occupancy {
        Occupancy::Free => Ok(()),
        Occupancy::Holds(held) => Err(SlotTaken(held.clone())),
    }
}

/// Checks the placement of the match `game` on a slot, which holds `occupancy` or does not exist
/// (`None`): the tournament is `pools`, and the slot exists, free or already holding `game`.
pub(crate) fn check_placement(
    status: Status,
    occupancy: Option<&Occupancy>,
    game: &Held,
) -> Result<(), SlotError> {
    status.check_pools()?;
    match occupancy {
        None => Err(invalid(
            "court, date, time",
            "the tournament has no such slot: define it first",
        )
        .into()),
        Some(Occupancy::Holds(held)) if held != game => Err(SlotTaken(held.clone()).into()),
        Some(Occupancy::Free | Occupancy::Holds(_)) => Ok(()),
    }
}

/// Checks that a match can leave its slot: the tournament is `pools`. The match then waits for a
/// slot, still `scheduled`: postponing a match is #22.
pub(crate) fn check_unplacement(status: Status) -> Result<(), SlotError> {
    Ok(status.check_pools()?)
}

/// The times of one court in a definition of slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CourtTimes {
    /// The number of the court, from 1.
    pub(crate) court: i64,
    pub(crate) times: Vec<TimeOfDay>,
}

/// A definition of slots in bulk: on each day of `days` from `from` to `to`, both included, a
/// slot at each time of each court. Its dates are not checked against those of the tournament.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) from: Date,
    pub(crate) to: Date,
    pub(crate) days: Vec<Day>,
    pub(crate) courts: Vec<CourtTimes>,
}

impl Definition {
    /// The slots of the definition, sorted, for a tournament of `status` with `courts` courts:
    /// the tournament has left draft, and the definition holds 1 to [`MAX_SLOTS`] slots.
    pub(crate) fn slots(&self, status: Status, courts: usize) -> Result<Vec<Slot>, SlotError> {
        check_not_draft(status)?;
        self.validate(courts)?;
        Ok(self.expand()?)
    }

    fn validate(&self, courts: usize) -> Result<(), Invalid> {
        if self.to < self.from {
            return Err(invalid("to", "is on or after from"));
        }
        if self.days.is_empty() {
            return Err(invalid("days", "holds at least one day of the week"));
        }
        if has_duplicates(&self.days) {
            return Err(invalid("days", "holds each day once"));
        }
        if self.courts.is_empty() {
            return Err(invalid("courts", "holds at least one court"));
        }
        let count = i64::try_from(courts).unwrap_or(i64::MAX);
        if self
            .courts
            .iter()
            .any(|court| !(1..=count).contains(&court.court))
        {
            return Err(invalid(
                "courts",
                format!("each court is the number of a court of the tournament, from 1 to {count}"),
            ));
        }
        let numbers: Vec<i64> = self.courts.iter().map(|court| court.court).collect();
        if has_duplicates(&numbers) {
            return Err(invalid("courts", "holds each court once"));
        }
        if self.courts.iter().any(|court| court.times.is_empty()) {
            return Err(invalid("courts", "each court holds at least one time"));
        }
        if self.courts.iter().any(|court| has_duplicates(&court.times)) {
            return Err(invalid("courts", "each court holds each time once"));
        }
        Ok(())
    }

    /// Walks the dates from `from` to `to`, and stops once the slots go past [`MAX_SLOTS`]: as
    /// each week holds a day of `days`, a long range stops within `7 * MAX_SLOTS` dates.
    fn expand(&self) -> Result<Vec<Slot>, Invalid> {
        let mut slots = Vec::new();
        let mut date = self.from;
        loop {
            if self.days.iter().any(|day| day.weekday() == date.weekday()) {
                for court in &self.courts {
                    for &time in &court.times {
                        if slots.len() == MAX_SLOTS {
                            return Err(invalid(
                                "slots",
                                format!(
                                    "a definition holds at most {MAX_SLOTS} slots: define the \
                                     others in another request"
                                ),
                            ));
                        }
                        slots.push(Slot {
                            date,
                            time,
                            court: court.court,
                        });
                    }
                }
            }
            if date >= self.to {
                break;
            }
            let Ok(next) = date.tomorrow() else { break };
            date = next;
        }
        if slots.is_empty() {
            return Err(invalid("days", "none of them falls from from to to"));
        }
        slots.sort_unstable();
        Ok(slots)
    }
}

fn has_duplicates<T: PartialEq>(items: &[T]) -> bool {
    items
        .iter()
        .enumerate()
        .any(|(index, item)| items[..index].contains(item))
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};

    use super::{
        CourtTimes, Day, Definition, Held, MAX_SLOTS, Occupancy, Slot, SlotError, SlotTaken,
        StillADraft, TimeOfDay, check_not_draft, check_placement, check_removal, check_unplacement,
        court_name,
    };
    use crate::domain::pool::PoolName;
    use crate::domain::slug::Slug;
    use crate::domain::status::{NotInPools, Status};

    const ALL: [Status; 5] = [
        Status::Draft,
        Status::Registration,
        Status::Pools,
        Status::Finals,
        Status::Finished,
    ];

    fn time(s: &str) -> TimeOfDay {
        TimeOfDay::parse(s).expect("should be a time")
    }

    fn held(number: i64) -> Held {
        Held {
            series: Slug::parse("1re-serie-a").expect("should be a slug"),
            pool: PoolName::parse("A").expect("should be a pool name"),
            number,
        }
    }

    /// The weekends from Saturday 2027-04-10 to Sunday 2027-04-18: court 1 at 10:00 and 14:00,
    /// court 2 at 10:00.
    fn weekends() -> Definition {
        Definition {
            from: date(2027, 4, 10),
            to: date(2027, 4, 18),
            days: vec![Day::Saturday, Day::Sunday],
            courts: vec![
                CourtTimes {
                    court: 1,
                    times: vec![time("14:00"), time("10:00")],
                },
                CourtTimes {
                    court: 2,
                    times: vec![time("10:00")],
                },
            ],
        }
    }

    fn invalid(definition: &Definition) -> String {
        match definition.slots(Status::Pools, 2) {
            Err(SlotError::Invalid(error)) => error.to_string(),
            other => panic!("should break a rule, got {other:?}"),
        }
    }

    #[test]
    fn times_are_hh_mm_from_00_00_to_23_59() {
        for valid in ["00:00", "09:05", "10:00", "23:59"] {
            assert_eq!(time(valid).to_string(), valid, "{valid} round trips");
        }
        for not_a_time in [
            "24:00",
            "23:60",
            "9:00",
            "09:5",
            "0900",
            "09h00",
            "09:00:00",
            "09-00",
            " 09:00",
            "+9:00",
            "０９:００",
            "",
        ] {
            assert_eq!(
                TimeOfDay::parse(not_a_time),
                None,
                "{not_a_time:?} is not a time"
            );
        }
        assert!(
            time("09:30") < time("10:00") && time("10:00") < time("23:59"),
            "times sort through the day"
        );
    }

    #[test]
    fn days_are_the_days_of_jiff() {
        let monday = date(2027, 4, 5);
        let days = [
            Day::Monday,
            Day::Tuesday,
            Day::Wednesday,
            Day::Thursday,
            Day::Friday,
            Day::Saturday,
            Day::Sunday,
        ];
        let mut day = monday;
        for expected in days {
            assert_eq!(expected.weekday(), day.weekday(), "{day} is a {expected:?}");
            day = day.tomorrow().expect("should have a next day");
        }
    }

    #[test]
    fn a_court_number_is_its_place_from_1() {
        let courts = ["Trinquet A".to_owned(), "Trinquet B".to_owned()];
        assert_eq!(
            court_name(&courts, 1),
            Some("Trinquet A"),
            "the first court"
        );
        assert_eq!(
            court_name(&courts, 2),
            Some("Trinquet B"),
            "the second court"
        );
        for number in [0, 3, -1, i64::MIN, i64::MAX] {
            assert_eq!(court_name(&courts, number), None, "no court {number}");
        }
    }

    #[test]
    fn slots_sort_by_date_then_time_then_court() {
        let slot = |day, at, court| Slot {
            date: date(2027, 4, day),
            time: time(at),
            court,
        };
        let mut slots = vec![
            slot(11, "10:00", 1),
            slot(10, "14:00", 1),
            slot(10, "10:00", 2),
            slot(10, "10:00", 1),
        ];
        slots.sort();
        assert_eq!(
            slots,
            vec![
                slot(10, "10:00", 1),
                slot(10, "10:00", 2),
                slot(10, "14:00", 1),
                slot(11, "10:00", 1),
            ],
            "the order of the calendar"
        );
    }

    #[test]
    fn a_definition_places_each_time_of_each_court_on_each_day() {
        let slots = weekends()
            .slots(Status::Registration, 2)
            .expect("should be a valid definition");
        let listed: Vec<String> = slots
            .iter()
            .map(|slot| format!("{} {} {}", slot.date, slot.time, slot.court))
            .collect();
        assert_eq!(
            listed,
            [
                "2027-04-10 10:00 1",
                "2027-04-10 10:00 2",
                "2027-04-10 14:00 1",
                "2027-04-11 10:00 1",
                "2027-04-11 10:00 2",
                "2027-04-11 14:00 1",
                "2027-04-17 10:00 1",
                "2027-04-17 10:00 2",
                "2027-04-17 14:00 1",
                "2027-04-18 10:00 1",
                "2027-04-18 10:00 2",
                "2027-04-18 14:00 1",
            ],
            "two weekends, three slots a day, in the order of the calendar"
        );
    }

    #[test]
    fn one_slot_is_a_definition_of_one_date_one_day_and_one_time() {
        let definition = Definition {
            from: date(2027, 4, 14),
            to: date(2027, 4, 14),
            days: vec![Day::Wednesday],
            courts: vec![CourtTimes {
                court: 2,
                times: vec![time("19:30")],
            }],
        };
        assert_eq!(
            definition.slots(Status::Pools, 2),
            Ok(vec![Slot {
                date: date(2027, 4, 14),
                time: time("19:30"),
                court: 2,
            }]),
            "a Wednesday evening on court 2"
        );
    }

    #[test]
    fn slots_are_defined_once_the_tournament_has_left_draft() {
        for status in ALL {
            let result = weekends().slots(status, 2);
            if status == Status::Draft {
                assert_eq!(
                    result,
                    Err(SlotError::StillADraft(StillADraft)),
                    "a draft's courts can still change"
                );
            } else {
                assert!(result.is_ok(), "{status:?} has final courts");
            }
            assert_eq!(
                check_not_draft(status).is_ok(),
                status != Status::Draft,
                "{status:?}"
            );
        }
        assert_eq!(
            StillADraft.to_string(),
            "status: slots are defined once the tournament has left draft, when its courts no \
             longer change",
            "the detail names the rule"
        );
    }

    #[test]
    fn the_status_comes_before_the_rules() {
        let definition = Definition {
            days: Vec::new(),
            ..weekends()
        };
        assert_eq!(
            definition.slots(Status::Draft, 2),
            Err(SlotError::StillADraft(StillADraft)),
            "409 before 422"
        );
    }

    #[test]
    fn a_definition_breaks_no_rule() {
        let with_court = |court: i64, times: &[&str]| CourtTimes {
            court,
            times: times.iter().map(|at| time(at)).collect(),
        };
        let cases = [
            (
                Definition {
                    from: date(2027, 4, 18),
                    to: date(2027, 4, 10),
                    ..weekends()
                },
                "to: is on or after from",
            ),
            (
                Definition {
                    days: Vec::new(),
                    ..weekends()
                },
                "days: holds at least one day of the week",
            ),
            (
                Definition {
                    days: vec![Day::Saturday, Day::Sunday, Day::Saturday],
                    ..weekends()
                },
                "days: holds each day once",
            ),
            (
                Definition {
                    courts: Vec::new(),
                    ..weekends()
                },
                "courts: holds at least one court",
            ),
            (
                Definition {
                    courts: vec![with_court(0, &["10:00"])],
                    ..weekends()
                },
                "courts: each court is the number of a court of the tournament, from 1 to 2",
            ),
            (
                Definition {
                    courts: vec![with_court(3, &["10:00"])],
                    ..weekends()
                },
                "courts: each court is the number of a court of the tournament, from 1 to 2",
            ),
            (
                Definition {
                    courts: vec![with_court(1, &["10:00"]), with_court(1, &["14:00"])],
                    ..weekends()
                },
                "courts: holds each court once",
            ),
            (
                Definition {
                    courts: vec![with_court(1, &[])],
                    ..weekends()
                },
                "courts: each court holds at least one time",
            ),
            (
                Definition {
                    courts: vec![with_court(1, &["10:00", "14:00", "10:00"])],
                    ..weekends()
                },
                "courts: each court holds each time once",
            ),
            (
                Definition {
                    from: date(2027, 4, 12),
                    to: date(2027, 4, 16),
                    ..weekends()
                },
                "days: none of them falls from from to to",
            ),
        ];
        for (definition, detail) in cases {
            assert_eq!(invalid(&definition), detail, "{detail}");
        }
    }

    #[test]
    fn a_definition_holds_at_most_max_slots() {
        let from = date(2027, 1, 1);
        let every_day = |to: Date, times: &[&str]| Definition {
            from,
            to,
            days: vec![
                Day::Monday,
                Day::Tuesday,
                Day::Wednesday,
                Day::Thursday,
                Day::Friday,
                Day::Saturday,
                Day::Sunday,
            ],
            courts: vec![CourtTimes {
                court: 1,
                times: times.iter().map(|at| time(at)).collect(),
            }],
        };
        let mut day_500 = from;
        for _ in 1..500 {
            day_500 = day_500.tomorrow().expect("should have a next day");
        }
        let full = every_day(day_500, &["10:00", "18:00"]);
        assert_eq!(
            full.slots(Status::Pools, 1).map(|slots| slots.len()),
            Ok(MAX_SLOTS),
            "500 days of 2 slots: the maximum"
        );
        let over = every_day(
            day_500.tomorrow().expect("should have a next day"),
            &["10:00", "18:00"],
        );
        assert_eq!(
            invalid(&over),
            format!(
                "slots: a definition holds at most {MAX_SLOTS} slots: define the others in \
                 another request"
            ),
            "one day more is too many"
        );
        let endless = Definition {
            from: date(0, 1, 1),
            to: Date::MAX,
            days: vec![Day::Sunday],
            ..every_day(from, &["10:00"])
        };
        assert!(
            matches!(endless.slots(Status::Pools, 1), Err(SlotError::Invalid(_))),
            "ten thousand years of Sundays stop at the maximum"
        );
    }

    #[test]
    fn a_definition_may_end_on_the_last_date() {
        let definition = Definition {
            from: date(9999, 12, 30),
            to: Date::MAX,
            days: vec![Day::Thursday, Day::Friday],
            courts: vec![CourtTimes {
                court: 1,
                times: vec![time("10:00")],
            }],
        };
        assert_eq!(
            definition.slots(Status::Pools, 1).map(|slots| slots.len()),
            Ok(2),
            "9999-12-30 is a Thursday and 9999-12-31 a Friday"
        );
    }

    #[test]
    fn a_slot_that_holds_a_match_is_not_removed() {
        assert_eq!(check_removal(&Occupancy::Free), Ok(()), "a free slot");
        assert_eq!(
            check_removal(&Occupancy::Holds(held(3))),
            Err(SlotTaken(held(3))),
            "a slot with a match"
        );
        assert_eq!(
            SlotTaken(held(3)).to_string(),
            "slot: holds match 3 of pool A of series 1re-serie-a",
            "the detail names the match, never a player"
        );
    }

    #[test]
    fn a_match_goes_on_a_free_slot_or_stays_on_its_own() {
        let game = held(1);
        assert_eq!(
            check_placement(Status::Pools, Some(&Occupancy::Free), &game),
            Ok(()),
            "a free slot"
        );
        assert_eq!(
            check_placement(Status::Pools, Some(&Occupancy::Holds(held(1))), &game),
            Ok(()),
            "the slot the match already holds"
        );
        assert_eq!(
            check_placement(Status::Pools, Some(&Occupancy::Holds(held(2))), &game),
            Err(SlotError::Taken(SlotTaken(held(2)))),
            "another match holds the slot"
        );
        assert_eq!(
            check_placement(Status::Pools, None, &game).map_err(|error| error.to_string()),
            Err("court, date, time: the tournament has no such slot: define it first".to_owned()),
            "no such slot"
        );
    }

    #[test]
    fn matches_are_placed_and_removed_from_their_slot_in_pools_only() {
        for status in ALL {
            let placed = check_placement(status, Some(&Occupancy::Free), &held(1));
            if status == Status::Pools {
                assert_eq!(placed, Ok(()), "placed in pools");
                assert_eq!(check_unplacement(status), Ok(()), "removed in pools");
            } else {
                let expected = Err(SlotError::NotInPools(NotInPools(status)));
                assert_eq!(placed, expected, "{status:?}: no placement");
                assert_eq!(
                    check_placement(status, None, &held(1)),
                    expected,
                    "{status:?}: the status comes before the slot"
                );
                assert_eq!(
                    check_unplacement(status),
                    expected,
                    "{status:?}: no removal"
                );
            }
        }
    }
}
