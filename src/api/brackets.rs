// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Brackets: `GET /bracket-templates`, and `GET`, `PUT` and
//! `DELETE /tournaments/:slug/series/:series/bracket`.
//!
//! The bracket of a series lists the matches of its final phase: each has a key, a phase and two
//! sides, a pool rank or the winner of an earlier match. The organizer sets it once the series is
//! drawn, while the tournament is `pools`: a copy of a template that txapela ships, or a bracket of
//! their own, checked against the pools of the series. A new draw or a move removes it. Reads are
//! public, but the bracket of a draft tournament answers 404 without the organizer token, like the
//! tournament; the templates are public and need no token. A bracket names pool ranks and match
//! keys, never a team or a player. Checks of a write come in this order: 401, then 404, then the
//! body (422: a template or matches, their form), then the status (409 `not-in-pools`), then the
//! bracket against the pools (422).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Request, Response, RouteContext};

use super::auth;
use super::matches::MatchPhase;
use super::problem::{ApiResult, Problem};
use super::series::find as find_series;
use super::tournaments::{stored, visible};
use super::{
    ATTEMPTS, database, from_value, json, no_content, read_value, refusal, series_param, slug_param,
};
use crate::db;
use crate::domain::bracket::{
    self, Bracket as DomainBracket, BracketMatch as DomainMatch, Choice, Entry, Side, SideEntry,
    Template,
};
#[cfg(test)]
use crate::domain::matches::Phase;

/// A side of a match of a bracket: `pool` and `rank`, or `winner_of`. Never a team: the
/// standings fill the pool ranks once the pools are played.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct BracketSide {
    /// With `rank`: a pool of the series, A to Z.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schema(nullable = false, pattern = "^[A-Z]$", example = "A"))]
    pool: Option<String>,
    /// With `pool`: a rank in its standings, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schema(nullable = false, minimum = 1, example = 1))]
    rank: Option<i64>,
    /// The key of an earlier match of the bracket, whose winner plays this match.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        test,
        schema(nullable = false, pattern = "^[A-Z][A-Z0-9]{0,7}$", example = "QF1")
    )]
    winner_of: Option<String>,
}

/// A match of a bracket.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct BracketMatch {
    /// Its key, unique in the bracket: QF1, SF2, B1, F…
    #[cfg_attr(test, schema(pattern = "^[A-Z][A-Z0-9]{0,7}$", example = "QF1"))]
    key: String,
    /// `barrage`, `quarter_final`, `semi_final` or `final`.
    phase: MatchPhase,
    /// Its two sides.
    #[cfg_attr(test, schema(min_items = 2, max_items = 2))]
    sides: Vec<BracketSide>,
}

/// `GET /tournaments/:slug/series/:series/bracket`, and the answer of a `PUT`.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct Bracket {
    /// The template the series copied its bracket from. Absent for a bracket of the organizer's
    /// own, or when the series has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schema(nullable = false, example = "two-pools-of-four"))]
    template: Option<String>,
    /// In the order of the organizer or the template. Empty while the series has no bracket.
    matches: Vec<BracketMatch>,
}

/// A pool that a template fits.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct BracketTemplatePool {
    #[cfg_attr(test, schema(pattern = "^[A-Z]$", example = "A"))]
    pool: String,
    /// The highest rank of the pool that the template takes: the pool holds at least as many
    /// teams.
    #[cfg_attr(test, schema(minimum = 1, example = 4))]
    min_teams: i64,
}

/// A bracket template of txapela.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct BracketTemplate {
    /// Its name, which `PUT …/bracket` takes.
    #[cfg_attr(test, schema(example = "two-pools-of-four"))]
    name: String,
    /// The pools it fits, by name, derived from its matches: a series uses it when it has
    /// exactly these pools, each holding at least `min_teams` teams.
    pools: Vec<BracketTemplatePool>,
    matches: Vec<BracketMatch>,
}

/// `GET /bracket-templates`.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
pub(super) struct BracketTemplateList {
    /// By name.
    templates: Vec<BracketTemplate>,
}

fn side_view(side: &Side) -> BracketSide {
    match side {
        Side::Rank { pool, rank } => BracketSide {
            pool: Some(pool.to_string()),
            rank: Some(*rank),
            winner_of: None,
        },
        Side::WinnerOf(key) => BracketSide {
            pool: None,
            rank: None,
            winner_of: Some(key.as_str().to_owned()),
        },
    }
}

fn match_view(game: &DomainMatch) -> BracketMatch {
    BracketMatch {
        key: game.key.as_str().to_owned(),
        phase: MatchPhase(game.phase.as_str()),
        sides: game.sides.iter().map(side_view).collect(),
    }
}

fn view(bracket: &DomainBracket) -> Bracket {
    Bracket {
        template: bracket
            .template
            .as_ref()
            .map(|name| name.as_str().to_owned()),
        matches: bracket.matches.iter().map(match_view).collect(),
    }
}

/// The templates that txapela ships: 500 when they do not parse, a bug that the unit tests of
/// `domain` catch first.
fn shipped() -> ApiResult<Vec<Template>> {
    bracket::templates().map_err(|error| Problem::from(worker::Error::RustError(error.to_string())))
}

/// List the bracket templates that txapela ships, by name, with the pools each one fits. Needs no
/// token.
#[cfg_attr(test, utoipa::path(
    get,
    path = "/api/v1/bracket-templates",
    operation_id = "listBracketTemplates",
    tag = "brackets",
    security(()),
    responses(
        (status = 200, description = "The bracket templates of txapela", body = BracketTemplateList),
    )
))]
pub(super) fn templates() -> ApiResult<Response> {
    let templates = shipped()?
        .iter()
        .map(|template| BracketTemplate {
            name: template.name.as_str().to_owned(),
            pools: template
                .fits()
                .into_iter()
                .map(|fit| BracketTemplatePool {
                    pool: fit.pool.to_string(),
                    min_teams: fit.min_teams,
                })
                .collect(),
            matches: template.matches.iter().map(match_view).collect(),
        })
        .collect();
    json(200, &BracketTemplateList { templates })
}

/// The bracket of a series, empty when it has none. The bracket of a draft only with the
/// organizer token.
#[cfg_attr(test, utoipa::path(
    get,
    path = "/api/v1/tournaments/{slug}/series/{series}/bracket",
    operation_id = "getBracket",
    tag = "brackets",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("series" = String, Path, description = "Series slug"),
    ),
    security((), ("bearer" = [])),
    responses(
        (status = 200, description = "The bracket of the series, empty matches when it has none", body = Bracket),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
    )
))]
pub(super) async fn get(req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    let viewer = auth::viewer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    visible(&db, &slug, viewer).await?;
    let key = series_param(&ctx)?;
    find_series(&db, &slug, &key).await?;
    let bracket = db::series::bracket(&db, &slug, &key)
        .await?
        .unwrap_or_default();
    json(200, &view(&bracket))
}

/// `phase` in a request: a phase of a bracket, never `pool`.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub(super) struct BracketPhase(String);

#[cfg(test)]
impl utoipa::PartialSchema for BracketPhase {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .description(Some(
                "The phase of a match of a bracket, in the order a series plays them: never pool.",
            ))
            .enum_values(Some(Phase::BRACKET.map(Phase::as_str)))
            .into()
    }
}

#[cfg(test)]
impl utoipa::ToSchema for BracketPhase {}

/// A side in a request: give `pool` and `rank`, or `winner_of`.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct BracketSideEntry {
    /// With `rank`: a pool of the series, A to Z.
    #[cfg_attr(test, schema(nullable = false, pattern = "^[A-Z]$", example = "A"))]
    pool: Option<String>,
    /// With `pool`: a rank in its standings, from 1, that the pool holds. No pool rank comes
    /// twice in a bracket.
    #[cfg_attr(test, schema(nullable = false, minimum = 1, example = 1))]
    rank: Option<i64>,
    /// The key of another match of the bracket, of an earlier phase (a barrage may take the
    /// winner of another barrage): the winner of that match plays this one.
    #[cfg_attr(
        test,
        schema(nullable = false, pattern = "^[A-Z][A-Z0-9]{0,7}$", example = "QF1")
    )]
    winner_of: Option<String>,
}

/// A match in a request.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct BracketMatchEntry {
    /// 1 to 8 characters, an uppercase letter then uppercase letters or digits, unique in the
    /// bracket.
    #[cfg_attr(test, schema(pattern = "^[A-Z][A-Z0-9]{0,7}$", example = "QF1"))]
    key: String,
    phase: BracketPhase,
    /// Its two sides.
    #[cfg_attr(test, schema(min_items = 2, max_items = 2))]
    sides: Vec<BracketSideEntry>,
}

impl From<BracketMatchEntry> for Entry {
    fn from(entry: BracketMatchEntry) -> Self {
        Self {
            key: entry.key,
            phase: entry.phase.0,
            sides: entry
                .sides
                .into_iter()
                .map(|side| SideEntry {
                    pool: side.pool,
                    rank: side.rank,
                    winner_of: side.winner_of,
                })
                .collect(),
        }
    }
}

/// `PUT /tournaments/:slug/series/:series/bracket`: a template, or matches of the organizer's
/// own.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct SetBracket {
    /// The name of a template of `GET /api/v1/bracket-templates`: the series keeps a copy of its
    /// matches. Give `template` or `matches`, not both.
    #[cfg_attr(test, schema(nullable = false, example = "two-pools-of-four"))]
    template: Option<String>,
    /// A bracket of the organizer's own: exactly one match whose phase is `final`, and every
    /// other match sending its winner to exactly one later match. Every pool of the series sends
    /// at least one team.
    #[cfg_attr(test, schema(nullable = false, max_items = 255))]
    matches: Option<Vec<BracketMatchEntry>>,
}

/// The choice of a body: 422 unless it gives exactly one of `template` and `matches`.
fn choice(value: Value) -> ApiResult<Choice> {
    let request: SetBracket = from_value(value)?;
    match (request.template, request.matches) {
        (Some(name), None) => Ok(Choice::Template(name)),
        (None, Some(matches)) => Ok(Choice::Matches(
            matches.into_iter().map(Entry::from).collect(),
        )),
        _ => Err(Problem::invalid(
            "template, matches: give exactly one of them",
        )),
    }
}

/// Set the bracket of a series, or replace it (organizer), while the tournament is `pools`: a copy
/// of a template, or a bracket of the organizer's own, checked against the pools of the series.
/// Every pool sends at least one team. A new draw or a move of a team removes it.
#[cfg_attr(test, utoipa::path(
    put,
    path = "/api/v1/tournaments/{slug}/series/{series}/bracket",
    operation_id = "setBracket",
    tag = "brackets",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("series" = String, Path, description = "Series slug"),
    ),
    request_body = SetBracket,
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The bracket of the series", body = Bracket),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 409, response = super::problem::responses::PoolsConflict),
        (status = 422, response = super::problem::responses::Unprocessable),
    )
))]
pub(super) async fn set(mut req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    auth::organizer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let mut tournament = stored(&db, &slug).await?;
    let key = series_param(&ctx)?;
    find_series(&db, &slug, &key).await?;
    let choice = choice(read_value(&mut req).await?)?;
    let bracket = bracket::choose(&choice, &shipped()?)?;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            tournament = stored(&db, &slug).await?;
        }
        let drawn = db::pools::load(&db, &slug, &key).await?;
        bracket::check_set(tournament.status, &bracket, &drawn.pools.pools)?;
        // Refused when a draw or a move changed the pools, or the tournament left `pools`, in
        // between: the next attempt checks the bracket against the new state.
        if db::series::set_bracket(&db, &slug, &key, drawn.pools.revision, &bracket).await? {
            return json(200, &view(&bracket));
        }
    }
    Err(refusal(Ok(())))
}

/// Remove the bracket of a series (organizer), while the tournament is `pools`. A series without
/// a bracket stays without one.
#[cfg_attr(test, utoipa::path(
    delete,
    path = "/api/v1/tournaments/{slug}/series/{series}/bracket",
    operation_id = "removeBracket",
    tag = "brackets",
    params(
        ("slug" = String, Path, description = "Tournament slug"),
        ("series" = String, Path, description = "Series slug"),
    ),
    security(("bearer" = [])),
    responses(
        (status = 204, description = "The series has no bracket"),
        (status = 401, response = super::problem::responses::Unauthorized),
        (status = 404, response = super::problem::responses::NotFound),
        (status = 409, response = super::problem::responses::PoolsConflict),
    )
))]
pub(super) async fn delete(req: Request, ctx: RouteContext<()>) -> ApiResult<Response> {
    auth::organizer(&req, &ctx.env)?;
    let slug = slug_param(&ctx)?;
    let db = database(&ctx.env)?;
    let mut tournament = stored(&db, &slug).await?;
    let key = series_param(&ctx)?;
    find_series(&db, &slug, &key).await?;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            tournament = stored(&db, &slug).await?;
        }
        bracket::check_removal(tournament.status)?;
        if db::series::remove_bracket(&db, &slug, &key).await? {
            return no_content();
        }
    }
    Err(refusal(Ok(())))
}
