// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Slots: `POST /tournaments/:slug/slots`, and `PUT` and `DELETE
//! /tournaments/:slug/slots/:court/:date/:time`.
//!
//! A slot is a court of the tournament at a civil date and a time of day, in Europe/Paris. Its
//! key is the number of its court, its place in the courts of the tournament from 1 (court names
//! are free text, which a path does not carry), its date `YYYY-MM-DD` and its time `HH:MM`. The
//! organizer defines slots once the tournament has left draft, when its courts no longer change:
//! in bulk, or one at a time. Both are idempotent: a slot that exists is kept, and removing a
//! slot that does not exist changes nothing. A slot that holds a match is not removed. The
//! calendar (`calendar.rs`) reads them.
//!
//! Checks come in this order: 401, then 404 (the tournament, then the court, date and time of a
//! path), then the body (422), then the status (409 `still-a-draft`), then the rules (422), then
//! the match a slot holds (409 `slot-taken`). A draft has no slot to find: its writes answer 409
//! before any lookup of the slot.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response, RouteContext};

use super::auth;
use super::problem::{ApiResult, Problem, ProblemType};
use super::tournaments::stored;
use super::{
    ATTEMPTS, court_param, database, date_param, from_value, json, no_content, read_value, refusal,
    slug_param, time_param,
};
use crate::db;
use crate::domain::civil::parse_date;
use crate::domain::slot::{
    self as domain, CourtTimes as DomainCourtTimes, Day, Definition, SlotError, TimeOfDay,
    court_name,
};

/// A court of the tournament.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct NumberedCourt {
    /// Its place in the courts of the tournament, from 1: the key of its slots.
    #[cfg_attr(test, schema(minimum = 1, example = 1))]
    number: i64,
    #[cfg_attr(test, schema(example = "Trinquet A"))]
    name: String,
}

/// The court of a number in `courts`: 500 when the tournament has no such court, since a slot
/// exists only on a court of its tournament.
pub(super) fn court_view(courts: &[String], number: i64) -> ApiResult<NumberedCourt> {
    let name = court_name(courts, number).ok_or_else(|| db::corrupt("courts.position"))?;
    Ok(NumberedCourt {
        number,
        name: name.to_owned(),
    })
}

/// The courts of a tournament, in order.
pub(super) fn courts_view(courts: &[String]) -> Vec<NumberedCourt> {
    courts
        .iter()
        .zip(1_i64..)
        .map(|(name, number)| NumberedCourt {
            number,
            name: name.clone(),
        })
        .collect()
}

/// A slot: a court of the tournament at a civil date and a time of day, in Europe/Paris.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct Slot {
    court: NumberedCourt,
    #[cfg_attr(test, schema(format = Date, example = "2027-04-10"))]
    date: String,
    /// `HH:MM`, from 00:00 to 23:59.
    #[cfg_attr(
        test,
        schema(pattern = "^([01][0-9]|2[0-3]):[0-5][0-9]$", example = "10:00")
    )]
    time: String,
}

/// The view of a slot, with the name of its court.
pub(super) fn slot_view(slot: domain::Slot, courts: &[String]) -> ApiResult<Slot> {
    Ok(Slot {
        court: court_view(courts, slot.court)?,
        date: slot.date.to_string(),
        time: slot.time.to_string(),
    })
}

/// The times of one court in a definition of slots.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct CourtTimes {
    /// The number of a court of the tournament: its place in its courts, from 1.
    #[cfg_attr(test, schema(minimum = 1, example = 1))]
    court: i64,
    /// Each time once, `HH:MM` in Europe/Paris.
    #[cfg_attr(test, schema(min_items = 1, example = json!(["10:00", "14:00"])))]
    times: Vec<String>,
}

/// `POST /tournaments/:slug/slots`: on each day of `days` from `from` to `to`, both included, a
/// slot at each time of each court.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct SlotDefinition {
    /// The first date, `YYYY-MM-DD` in Europe/Paris. The dates of the tournament do not bound
    /// it.
    #[cfg_attr(test, schema(format = Date, example = "2027-04-10"))]
    from: String,
    /// The last date, on or after `from`.
    #[cfg_attr(test, schema(format = Date, example = "2027-06-12"))]
    to: String,
    /// The days of the week that get slots, each once.
    #[cfg_attr(test, schema(min_items = 1, example = json!(["saturday", "sunday"])))]
    days: Vec<Day>,
    /// Each court once, with its times.
    #[cfg_attr(test, schema(min_items = 1))]
    courts: Vec<CourtTimes>,
}

/// The definition of a body: 422 unless its dates and times have their form.
fn definition(value: Value) -> ApiResult<Definition> {
    let body: SlotDefinition = from_value(value)?;
    let date = |field: &str, value: &str| {
        parse_date(value).ok_or_else(|| Problem::invalid(format!("{field}: is a date YYYY-MM-DD")))
    };
    let courts = body
        .courts
        .into_iter()
        .enumerate()
        .map(|(index, court)| {
            let times = court
                .times
                .iter()
                .map(|time| {
                    TimeOfDay::parse(time).ok_or_else(|| {
                        Problem::invalid(format!(
                            "courts[{index}].times: each is a time HH:MM from 00:00 to 23:59"
                        ))
                    })
                })
                .collect::<ApiResult<Vec<_>>>()?;
            Ok(DomainCourtTimes {
                court: court.court,
                times,
            })
        })
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(Definition {
        from: date("from", &body.from)?,
        to: date("to", &body.to)?,
        days: body.days,
        courts,
    })
}

/// `POST /tournaments/:slug/slots`: what the definition wrote.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct SlotsDefined {
    /// The slots the definition added.
    #[cfg_attr(test, schema(minimum = 0, example = 18))]
    added: usize,
    /// The slots of the definition that already existed, kept as they were.
    #[cfg_attr(test, schema(minimum = 0, example = 2))]
    existing: usize,
}

/// Define slots in bulk (organizer), once the tournament has left draft: on each day of `days`
/// from `from` to `to`, a slot at each time of each court, at most 1000 at once. A slot that
/// exists is kept, with the match it holds: the same definition can be sent again.
#[cfg_attr(test, utoipa::path(
    post,
    path = "/api/v1/tournaments/{slug}/slots",
    operation_id = "defineSlots",
    tag = "calendar",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
    ),
    request_body = SlotDefinition,
    security(("bearer" = [])),
    responses(
        (status = 200, description = "How many slots the definition added, and kept", body = SlotsDefined),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 409, response = super::problem::responses::SlotsConflict),
        (status = 422, response = super::problem::responses::Unprocessable),
    )
))]
pub(super) async fn define(mut req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    auth::organizer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let tournament = stored(&db, &slug).await?;
    let definition = definition(read_value(&mut req).await?)?;
    let slots = definition.slots(tournament.status, tournament.courts.len())?;
    // The status never goes back to draft: the guard of the insert holds, and a slot it did not
    // insert already existed.
    let added = db::slots::define(&db, &slug, &slots).await?;
    json(
        200,
        &SlotsDefined {
            added,
            existing: slots.len().saturating_sub(added),
        },
    )
}

/// The slot of a path in a tournament with `courts`: 404 when its court, date or time cannot be
/// one, or the tournament has no such court.
fn slot_param(ctx: &RouteContext<()>, courts: &[String]) -> ApiResult<domain::Slot> {
    let court = court_param(ctx)?;
    let date = date_param(ctx)?;
    let time = time_param(ctx)?;
    court_name(courts, court).ok_or_else(|| Problem::new(ProblemType::NotFound))?;
    Ok(domain::Slot { date, time, court })
}

/// Add one slot (organizer), once the tournament has left draft: 201 when it is new, 200 when it
/// exists, kept with the match it holds.
#[cfg_attr(test, utoipa::path(
    put,
    path = "/api/v1/tournaments/{slug}/slots/{court}/{date}/{time}",
    operation_id = "addSlot",
    tag = "calendar",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("court" = i64, Path, description = "Court number: its place in the courts of the tournament, from 1"),
        ("date" = String, Path, description = "Civil date YYYY-MM-DD, Europe/Paris"),
        ("time" = String, Path, description = "Time HH:MM, Europe/Paris; the colon may be sent as %3A"),
    ),
    security(("bearer" = [])),
    responses(
        (status = 201, description = "The slot, added", body = Slot),
        (status = 200, description = "The slot, which already existed", body = Slot),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 409, response = super::problem::responses::SlotsConflict),
    )
))]
pub(super) async fn add(req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    auth::organizer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let tournament = stored(&db, &slug).await?;
    let slot = slot_param(&ctx, &tournament.courts)?;
    domain::check_not_draft(tournament.status).map_err(SlotError::from)?;
    let added = db::slots::define(&db, &slug, &[slot]).await?;
    json(
        if added > 0 { 201 } else { 200 },
        &slot_view(slot, &tournament.courts)?,
    )
}

/// Remove one slot (organizer), once the tournament has left draft, while it holds no match: a
/// match leaves its slot first. Removing a slot that does not exist changes nothing.
#[cfg_attr(test, utoipa::path(
    delete,
    path = "/api/v1/tournaments/{slug}/slots/{court}/{date}/{time}",
    operation_id = "removeSlot",
    tag = "calendar",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("court" = i64, Path, description = "Court number: its place in the courts of the tournament, from 1"),
        ("date" = String, Path, description = "Civil date YYYY-MM-DD, Europe/Paris"),
        ("time" = String, Path, description = "Time HH:MM, Europe/Paris; the colon may be sent as %3A"),
    ),
    security(("bearer" = [])),
    responses(
        (status = 204, description = "The slot is gone, or never existed"),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 409, response = super::problem::responses::SlotsConflict),
    )
))]
pub(super) async fn remove(req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    auth::organizer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let tournament = stored(&db, &slug).await?;
    let slot = slot_param(&ctx, &tournament.courts)?;
    domain::check_not_draft(tournament.status).map_err(SlotError::from)?;
    for _ in 0..ATTEMPTS {
        let Some(occupancy) = db::slots::occupancy(&db, &slug, slot).await? else {
            return no_content();
        };
        domain::check_removal(&occupancy).map_err(SlotError::from)?;
        // Refused when a match took the slot, or another request removed it, in between: the
        // next attempt reads which.
        if db::slots::remove(&db, &slug, slot).await? {
            return no_content();
        }
    }
    Err(refusal(Ok(())))
}
