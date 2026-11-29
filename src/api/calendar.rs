// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The calendar: `GET /tournaments/:slug/calendar`.
//!
//! Every slot of the tournament, grouped by the ISO week of its date in Europe/Paris, each with
//! the match it holds: a grid of one column per court and one row per time, week by week. The
//! optional query `?week=YYYY-Www` keeps one week. The calendar is public, but a draft's answers
//! 404 without the organizer token, like the tournament. A match shows the public view of its
//! teams to every caller: numbers, player names and clubs, never a licence or a contact. Checks
//! come in this order: 401, then 404, then the query (422).

use std::collections::HashMap;

use serde::Serialize;
use worker::{Request, Response, RouteContext};

use super::auth;
use super::matches::{MatchPhase, MatchState};
use super::pools::{TeamSummary, summary};
use super::problem::{ApiResult, Problem};
use super::slots::{NumberedCourt, court_view, courts_view};
use super::tournaments::visible;
use super::{database, json, slug_param};
use crate::db;
use crate::db::slots::Entry;
use crate::domain::calendar::{IsoWeek, by_week};
use crate::domain::player::Player;

/// The match a slot holds.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct CalendarMatch {
    /// The slug of its series.
    #[cfg_attr(test, schema(example = "1re-serie-a"))]
    series: String,
    phase: MatchPhase,
    /// Its pool: A, B, C…
    #[cfg_attr(test, schema(pattern = "^[A-Z]$", example = "A"))]
    pool: String,
    /// Its number within the pool.
    #[cfg_attr(test, schema(minimum = 1, example = 1))]
    number: i64,
    /// The two teams, the better seed first.
    #[cfg_attr(test, schema(min_items = 2, max_items = 2))]
    teams: Vec<TeamSummary>,
    state: MatchState,
}

/// A slot of the calendar.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct CalendarSlot {
    court: NumberedCourt,
    #[cfg_attr(test, schema(format = Date, example = "2027-04-10"))]
    date: String,
    /// `HH:MM`, Europe/Paris.
    #[cfg_attr(
        test,
        schema(pattern = "^([01][0-9]|2[0-3]):[0-5][0-9]$", example = "10:00")
    )]
    time: String,
    /// The match it holds. Absent: the slot is free.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schema(nullable = false))]
    game: Option<CalendarMatch>,
}

/// The slots of an ISO week.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct CalendarWeek {
    /// `YYYY-Www`: weeks start on Monday, and week 1 holds the first Thursday of its year.
    #[cfg_attr(
        test,
        schema(
            pattern = "^[0-9]{4}-W(0[1-9]|[1-4][0-9]|5[0-3])$",
            example = "2027-W14"
        )
    )]
    week: String,
    /// By date, then time, then court.
    slots: Vec<CalendarSlot>,
}

/// `GET /tournaments/:slug/calendar`.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct Calendar {
    /// The courts of the tournament, in order: the columns of the grid.
    courts: Vec<NumberedCourt>,
    /// By week. Without `week`, the weeks that have slots; with it, that week alone, even
    /// without a slot.
    weeks: Vec<CalendarWeek>,
}

fn slot_view(
    entry: Entry,
    courts: &[String],
    players: &HashMap<i64, Vec<Player>>,
) -> ApiResult<CalendarSlot> {
    Ok(CalendarSlot {
        court: court_view(courts, entry.slot.court)?,
        date: entry.slot.date.to_string(),
        time: entry.slot.time.to_string(),
        game: entry.held.map(|(series, game)| CalendarMatch {
            series: series.as_str().to_owned(),
            phase: MatchPhase(game.phase.as_str()),
            pool: game.pool.to_string(),
            number: game.number,
            teams: game
                .teams
                .iter()
                .map(|&number| summary(number, players))
                .collect(),
            state: MatchState(game.state.as_str()),
        }),
    })
}

/// The `week` of the query: 422 when it is not an ISO week, or given twice.
fn week_query(req: &Request) -> ApiResult<Option<IsoWeek>> {
    let url = req.url()?;
    let weeks: Vec<String> = url
        .query_pairs()
        .filter(|(name, _)| name == "week")
        .map(|(_, value)| value.into_owned())
        .collect();
    match weeks.as_slice() {
        [] => Ok(None),
        [week] => IsoWeek::parse(week).map(Some).ok_or_else(|| {
            Problem::invalid("week: is an ISO week YYYY-Www that its year has, such as 2027-W14")
        }),
        _ => Err(Problem::invalid("week: give it once")),
    }
}

/// The calendar of a tournament: its slots by ISO week, each with the match it holds. The
/// calendar of a draft only with the organizer token.
#[cfg_attr(test, utoipa::path(
    get,
    path = "/api/v1/tournaments/{slug}/calendar",
    operation_id = "getCalendar",
    tag = "calendar",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("week" = Option<String>, Query, description = "An ISO week YYYY-Www, such as 2027-W14: \
            that week alone"),
    ),
    security((), ("bearer" = [])),
    responses(
        (status = 200, description = "The slots of the tournament by ISO week", body = Calendar),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 422, response = super::problem::responses::Unprocessable),
    )
))]
pub(super) async fn get(req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    let viewer = auth::viewer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let tournament = visible(&db, &slug, viewer).await?;
    let week = week_query(&req)?;
    let calendar = db::slots::calendar(&db, &slug, week).await?;
    let mut weeks = by_week(calendar.entries, |entry| entry.slot.date)
        .into_iter()
        .map(|(week, entries)| {
            Ok(CalendarWeek {
                week: week.to_string(),
                slots: entries
                    .into_iter()
                    .map(|entry| slot_view(entry, &tournament.courts, &calendar.players))
                    .collect::<ApiResult<Vec<_>>>()?,
            })
        })
        .collect::<ApiResult<Vec<_>>>()?;
    if let (Some(week), true) = (week, weeks.is_empty()) {
        weeks.push(CalendarWeek {
            week: week.to_string(),
            slots: Vec::new(),
        });
    }
    json(
        200,
        &Calendar {
            courts: courts_view(&tournament.courts),
            weeks,
        },
    )
}
