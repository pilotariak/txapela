// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `slots`: the slots of the courts of a tournament, and the calendar that reads them with the
//! matches they hold.
//!
//! The INTEGER PRIMARY KEY of a slot never leaves D1: statements find a slot by the slug of its
//! tournament, the number of its court (`courts.position`), its date and its time. A match holds
//! a slot through `matches.slot_id`, whose unique index keeps one match per slot (`matches.rs`
//! writes it).
//!
//! The writes of the slots carry their condition in their SQL: the tournament has left draft,
//! and a slot is removed only while it holds no match.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;
use worker::wasm_bindgen::JsValue;
use worker::{D1Database, Result};

use super::{
    Guard, batch, changes, corrupt, date, int, matches, players, read_date, statement, text, write,
};
use crate::domain::calendar::IsoWeek;
use crate::domain::matches::Match;
use crate::domain::player::Player;
use crate::domain::pool::PoolName;
use crate::domain::slot::{Held, Occupancy, Slot, TimeOfDay};
use crate::domain::slug::Slug;
use crate::domain::status::Status;

/// The condition of a write of the slots on the tournament `g`: it has left draft. Its status
/// never goes back to draft, so the condition holds from the route's check on; the SQL carries it
/// all the same.
fn guard() -> Guard {
    Guard::new(
        "g.status <> ?".to_owned(),
        vec![text(Status::Draft.as_str())],
    )
}

/// `SELECT sl.id FROM slots sl …`: the slot of a key in the tournament of a slug, and its
/// parameters.
pub(super) fn select_id(tournament: &Slug, slot: Slot) -> (&'static str, Vec<JsValue>) {
    (
        "SELECT sl.id AS id FROM slots sl JOIN courts c ON c.id = sl.court_id \
         JOIN tournaments t ON t.id = c.tournament_id \
         WHERE t.slug = ? AND c.position = ? AND sl.date = ? AND sl.time = ?",
        vec![
            text(tournament.as_str()),
            int(slot.court),
            date(slot.date),
            text(&slot.time.to_string()),
        ],
    )
}

/// A slot read from its columns: all three, or none for a match without a slot.
pub(super) fn read(
    court: Option<i64>,
    date: Option<&str>,
    time: Option<&str>,
) -> Result<Option<Slot>> {
    match (court, date, time) {
        (None, None, None) => Ok(None),
        (Some(court), Some(date), Some(time)) => Ok(Some(Slot {
            date: read_date("slots.date", date)?,
            time: TimeOfDay::parse(time).ok_or_else(|| corrupt("slots.time"))?,
            court,
        })),
        _ => Err(corrupt("matches.slot_id")),
    }
}

/// Inserts slots in the courts of a tournament that has left draft, in one statement that reads
/// them as a JSON array: a slot that exists is kept. How many slots it inserted.
pub(crate) async fn define(db: &D1Database, tournament: &Slug, slots: &[Slot]) -> Result<usize> {
    let rows: Vec<_> = slots
        .iter()
        .map(|slot| json!([slot.court, slot.date.to_string(), slot.time.to_string()]))
        .collect();
    let (from, guard_values) = guard().tournament(tournament.as_str());
    let mut bound = vec![super::json(&json!(rows))];
    bound.extend(guard_values);
    // The WHERE keeps SQLite from reading ON CONFLICT as the constraint of the join.
    let result = statement(
        db,
        &format!(
            "INSERT INTO slots (court_id, date, time) \
             SELECT c.id, json_extract(j.value, '$[1]'), json_extract(j.value, '$[2]') \
             FROM json_each(?) j JOIN courts c ON c.position = json_extract(j.value, '$[0]') \
             WHERE c.tournament_id IN (SELECT g.id {from}) \
             ON CONFLICT (court_id, date, time) DO NOTHING"
        ),
        &bound,
    )?
    .run()
    .await?;
    changes(Some(&result))
}

#[derive(Deserialize)]
struct HolderRow {
    series: Option<String>,
    pool: Option<i64>,
    number: Option<i64>,
}

/// What the slot of a key holds: `None` when the tournament has no such slot.
pub(crate) async fn occupancy(
    db: &D1Database,
    tournament: &Slug,
    slot: Slot,
) -> Result<Option<Occupancy>> {
    let (id, values) = select_id(tournament, slot);
    statement(
        db,
        &format!(
            "SELECT s.slug AS series, p.number AS pool, x.number AS number FROM ({id}) k \
             LEFT JOIN matches x ON x.slot_id = k.id LEFT JOIN series s ON s.id = x.series_id \
             LEFT JOIN pools p ON p.id = x.pool_id"
        ),
        &values,
    )?
    .first::<HolderRow>(None)
    .await?
    .map(|row| match (row.series, row.pool, row.number) {
        (None, None, None) => Ok(Occupancy::Free),
        (Some(series), Some(pool), Some(number)) => Ok(Occupancy::Holds(Held {
            series: Slug::parse(&series).ok_or_else(|| corrupt("series.slug"))?,
            pool: PoolName::from_number(pool).ok_or_else(|| corrupt("pools.number"))?,
            number,
        })),
        _ => Err(corrupt("matches.pool_id")),
    })
    .transpose()
}

/// Removes a slot that holds no match from a tournament that has left draft: `false` when the
/// slot does not exist or holds a match, and nothing is removed. The foreign key of
/// `matches.slot_id` refuses the removal of a slot that holds a match too.
pub(crate) async fn remove(db: &D1Database, tournament: &Slug, slot: Slot) -> Result<bool> {
    let (from, guard_values) = guard().tournament(tournament.as_str());
    let mut bound = vec![int(slot.court)];
    bound.extend(guard_values);
    bound.extend([date(slot.date), text(&slot.time.to_string())]);
    write(statement(
        db,
        &format!(
            "DELETE FROM slots WHERE court_id = (SELECT c.id FROM courts c WHERE c.position = ? \
             AND c.tournament_id IN (SELECT g.id {from})) AND date = ? AND time = ? \
             AND NOT EXISTS (SELECT 1 FROM matches x WHERE x.slot_id = slots.id)"
        ),
        &bound,
    )?)
    .await
}

/// A slot of the calendar, and the match it holds with the slug of its series.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) slot: Slot,
    pub(crate) held: Option<(Slug, Match)>,
}

/// The slots of a tournament and the matches they hold.
#[derive(Clone, Debug, Default)]
pub(crate) struct Calendar {
    /// By date, then time, then court.
    pub(crate) entries: Vec<Entry>,
    /// The players of the teams of those matches, by team number, in the organizer's order.
    /// Their public fields only: the calendar never selects a licence or a contact.
    pub(crate) players: HashMap<i64, Vec<Player>>,
}

/// A slot, and the columns of the match it holds, all `NULL` for a free slot.
#[derive(Deserialize)]
struct CalendarRow {
    court: i64,
    date: String,
    time: String,
    series: Option<String>,
    pool: Option<i64>,
    phase: Option<String>,
    number: Option<i64>,
    round: Option<i64>,
    team_a: Option<i64>,
    team_b: Option<i64>,
    state: Option<String>,
    score_a: Option<i64>,
    score_b: Option<i64>,
    forfeit: Option<String>,
}

/// A column that a slot holding a match has.
fn needed<T>(value: Option<T>, column: &str) -> Result<T> {
    value.ok_or_else(|| corrupt(column))
}

impl TryFrom<CalendarRow> for Entry {
    type Error = worker::Error;

    fn try_from(row: CalendarRow) -> Result<Self> {
        let slot = Slot {
            date: read_date("slots.date", &row.date)?,
            time: TimeOfDay::parse(&row.time).ok_or_else(|| corrupt("slots.time"))?,
            court: row.court,
        };
        let Some(series) = row.series else {
            return Ok(Self { slot, held: None });
        };
        let game = Match::try_from(matches::Row {
            pool: needed(row.pool, "matches.pool_id")?,
            phase: needed(row.phase, "matches.phase")?,
            number: needed(row.number, "matches.number")?,
            round: needed(row.round, "matches.round")?,
            team_a: needed(row.team_a, "matches.team_a_id")?,
            team_b: needed(row.team_b, "matches.team_b_id")?,
            state: needed(row.state, "matches.state")?,
            score_a: row.score_a,
            score_b: row.score_b,
            forfeit: row.forfeit,
            court: Some(row.court),
            slot_date: Some(row.date),
            slot_time: Some(row.time),
        })?;
        let series = Slug::parse(&series).ok_or_else(|| corrupt("series.slug"))?;
        Ok(Self {
            slot,
            held: Some((series, game)),
        })
    }
}

/// The slots of a tournament, those of `week` or all of them, by date, time and court, with the
/// matches they hold and the public fields of the players of those matches. One batch: two reads
/// of one snapshot.
pub(crate) async fn calendar(
    db: &D1Database,
    tournament: &Slug,
    week: Option<IsoWeek>,
) -> Result<Calendar> {
    let mut values = vec![text(tournament.as_str())];
    let range = match week {
        Some(week) => {
            let (first, last) = week.dates();
            values.extend([date(first), date(last)]);
            " AND sl.date BETWEEN ? AND ?"
        }
        None => "",
    };
    let results = batch(
        db,
        vec![
            statement(
                db,
                &format!(
                    "SELECT c.position AS court, sl.date AS date, sl.time AS time, \
                     s.slug AS series, p.number AS pool, x.phase AS phase, x.number AS number, \
                     x.round AS round, a.number AS team_a, b.number AS team_b, \
                     x.state AS state, x.score_a AS score_a, x.score_b AS score_b, \
                     x.forfeit AS forfeit \
                     FROM slots sl JOIN courts c ON c.id = sl.court_id \
                     JOIN tournaments t ON t.id = c.tournament_id \
                     LEFT JOIN matches x ON x.slot_id = sl.id \
                     LEFT JOIN series s ON s.id = x.series_id \
                     LEFT JOIN pools p ON p.id = x.pool_id \
                     LEFT JOIN teams a ON a.id = x.team_a_id \
                     LEFT JOIN teams b ON b.id = x.team_b_id \
                     WHERE t.slug = ?{range} ORDER BY sl.date, sl.time, c.position"
                ),
                &values,
            )?,
            players::select_placed(db, tournament)?,
        ],
    )
    .await?;
    let [slot_rows, player_rows] = results.as_slice() else {
        return Err(worker::Error::RustError(
            "a batch of two reads returned another number of results".to_owned(),
        ));
    };
    let entries = slot_rows
        .results::<CalendarRow>()?
        .into_iter()
        .map(Entry::try_from)
        .collect::<Result<Vec<_>>>()?;
    let mut players: HashMap<i64, Vec<Player>> = HashMap::new();
    for row in player_rows.results::<players::PublicRow>()? {
        players.entry(row.number).or_default().push(row.into());
    }
    Ok(Calendar { entries, players })
}
