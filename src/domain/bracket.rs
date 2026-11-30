// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The bracket of a series: the matches of its final phase, each with a key, a phase and two
//! sides. A side is a pool rank, such as the second of pool B, or the winner of an earlier match,
//! never the loser of one: a bracket has no third-place match, and the winner of its final wins
//! the series.
//!
//! The organizer chooses the bracket of each series once its pools are drawn: a template that
//! txapela ships (`bracket_templates.json`, embedded at compile time), or a bracket of their own.
//! The series keeps its own copy, with the name of the template it came from, so a template that
//! changes never changes a series. A bracket holds no team and no player: it names pool ranks and
//! match keys, which the standings fill once the pools are played (#10).
//!
//! A bracket is checked in two steps. [`choose`] reads the body of a request: the template it
//! names, or the form of each key, phase and side of its own matches. [`check_set`] then checks
//! the status of the tournament and the bracket against the pools of the series. A problem names
//! its place by its index, such as `matches[3].sides[1].rank`, never by a key, a pool letter or a
//! template name of the body.

use core::fmt;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::matches::Phase;
use super::pool::{Pool, PoolName};
use super::slug::Slug;
use super::status::{NotInPools, Status};

/// The most matches of a bracket: more than a knockout of the 182 teams that 26 pools of 7 hold.
pub(crate) const MAX_MATCHES: usize = 255;

/// The longest key of a match, in characters.
const MAX_KEY_CHARS: usize = 8;

/// What a key looks like: the reason of the 422 answered to another value.
const KEY_RULE: &str = "1 to 8 characters, an uppercase letter then uppercase letters or digits";

/// What a template name looks like, the form of a slug: the reason of the 422 answered to another
/// value.
const TEMPLATE_RULE: &str = "3 to 64 characters among a-z, 0-9 and single hyphens, starting and \
    ending with a letter or a digit";

/// The templates that txapela ships, as JSON: a new format is a new template, not new code.
const TEMPLATES: &str = include_str!("bracket_templates.json");

/// The key of a match in its bracket, such as `QF1`, `SF2`, `B1` or `F`: 1 to 8 characters, an
/// uppercase letter then uppercase letters or digits, unique in the bracket. The final phase of
/// #10 uses it as the public key of a match of the bracket.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MatchKey(String);

impl MatchKey {
    /// A key, or `None` when `s` breaks the rule.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        let valid = (1..=MAX_KEY_CHARS).contains(&bytes.len())
            && bytes.first().is_some_and(u8::is_ascii_uppercase)
            && bytes
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        valid.then(|| Self(s.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// One of the two sides of a match of a bracket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// The team at `rank` in the standings of `pool`, from 1.
    Rank { pool: PoolName, rank: i64 },
    /// The winner of another match of the bracket.
    WinnerOf(MatchKey),
}

/// A match of a bracket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BracketMatch {
    pub(crate) key: MatchKey,
    /// A phase of [`Phase::BRACKET`], never [`Phase::Pool`].
    pub(crate) phase: Phase,
    pub(crate) sides: [Side; 2],
}

impl BracketMatch {
    fn to_value(&self) -> Value {
        let sides: Vec<Value> = self
            .sides
            .iter()
            .map(|side| match side {
                Side::Rank { pool, rank } => json!({ "pool": pool.to_string(), "rank": rank }),
                Side::WinnerOf(key) => json!({ "winner_of": key.as_str() }),
            })
            .collect();
        json!({ "key": self.key.as_str(), "phase": self.phase.as_str(), "sides": sides })
    }
}

/// The bracket of a series: its matches in the order of the organizer or the template, and the
/// name of the template it was copied from. A series without a bracket has none: the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bracket {
    /// The template the bracket was copied from: `None` for a bracket of the organizer's own.
    /// Only a name: the series keeps its own copy of the matches.
    pub(crate) template: Option<Slug>,
    pub(crate) matches: Vec<BracketMatch>,
}

/// The JSON that `series.bracket` stores.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    template: Option<String>,
    matches: Vec<Entry>,
}

impl Bracket {
    /// The JSON that `series.bracket` stores: `{"template", "matches"}`, the matches in the form
    /// of a request, the template left out for a bracket of the organizer's own.
    pub(crate) fn to_value(&self) -> Value {
        let mut object = Map::new();
        if let Some(name) = &self.template {
            object.insert("template".to_owned(), Value::from(name.as_str()));
        }
        object.insert(
            "matches".to_owned(),
            Value::Array(self.matches.iter().map(BracketMatch::to_value).collect()),
        );
        Value::Object(object)
    }

    /// The bracket that `series.bracket` stores: `None` when the text is not one, which the code
    /// never writes.
    pub(crate) fn from_stored(text: &str) -> Option<Self> {
        let stored: Stored = serde_json::from_str(text).ok()?;
        let template = match stored.template {
            Some(name) => Some(Slug::parse(&name)?),
            None => None,
        };
        Some(Self {
            template,
            matches: parse(&stored.matches).ok()?,
        })
    }
}

/// A match as written, before its checks: in the body of a request, in a template or in the
/// stored column.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) phase: String,
    pub(crate) sides: Vec<SideEntry>,
}

/// A side as written: `pool` and `rank`, or `winner_of`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SideEntry {
    pub(crate) pool: Option<String>,
    pub(crate) rank: Option<i64>,
    pub(crate) winner_of: Option<String>,
}

/// What the body of a request chooses: a template by its name, or matches of the organizer's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Template(String),
    Matches(Vec<Entry>),
}

/// A bracket that the tournament forbids, or that breaks a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BracketError {
    /// The tournament is not in its pools.
    NotInPools(NotInPools),
    /// The bracket breaks a rule: `place` names where, by index, such as
    /// `matches[3].sides[1].rank`.
    Invalid { place: String, reason: String },
}

impl fmt::Display for BracketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInPools(error) => error.fmt(f),
            Self::Invalid { place, reason } => write!(f, "{place}: {reason}"),
        }
    }
}

impl std::error::Error for BracketError {}

impl From<NotInPools> for BracketError {
    fn from(error: NotInPools) -> Self {
        Self::NotInPools(error)
    }
}

fn broken(place: impl Into<String>, reason: impl Into<String>) -> BracketError {
    BracketError::Invalid {
        place: place.into(),
        reason: reason.into(),
    }
}

/// The matches of a bracket in their form: at most [`MAX_MATCHES`], each with a key unique in
/// the bracket, a phase of [`Phase::BRACKET`] and two sides, each a pool rank or the winner of a
/// match. What they refer to is checked against the pools of the series by [`check`].
fn parse(entries: &[Entry]) -> Result<Vec<BracketMatch>, BracketError> {
    if entries.len() > MAX_MATCHES {
        return Err(broken(
            "matches",
            format!("holds at most {MAX_MATCHES} matches"),
        ));
    }
    let mut keys = HashSet::new();
    let mut matches = Vec::with_capacity(entries.len());
    for (at, entry) in entries.iter().enumerate() {
        let place = format!("matches[{at}]");
        let key =
            MatchKey::parse(&entry.key).ok_or_else(|| broken(format!("{place}.key"), KEY_RULE))?;
        if !keys.insert(key.clone()) {
            return Err(broken(
                format!("{place}.key"),
                "another match of the bracket has this key",
            ));
        }
        let phase = entry
            .phase
            .parse::<Phase>()
            .ok()
            .filter(|phase| Phase::BRACKET.contains(phase))
            .ok_or_else(|| {
                broken(
                    format!("{place}.phase"),
                    "is barrage, quarter_final, semi_final or final: a bracket holds no pool match",
                )
            })?;
        let [a, b] = entry.sides.as_slice() else {
            return Err(broken(
                format!("{place}.sides"),
                "holds the two sides of the match",
            ));
        };
        let sides = [side(&place, 0, a)?, side(&place, 1, b)?];
        matches.push(BracketMatch { key, phase, sides });
    }
    Ok(matches)
}

/// The side `index` of the match at `place`, in its form.
fn side(place: &str, index: usize, entry: &SideEntry) -> Result<Side, BracketError> {
    let place = format!("{place}.sides[{index}]");
    match (&entry.pool, entry.rank, &entry.winner_of) {
        (Some(pool), Some(rank), None) => {
            let pool = PoolName::parse(pool).ok_or_else(|| {
                broken(format!("{place}.pool"), "is one uppercase letter, A to Z")
            })?;
            if rank < 1 {
                return Err(broken(format!("{place}.rank"), "is an integer from 1"));
            }
            Ok(Side::Rank { pool, rank })
        }
        (None, None, Some(key)) => MatchKey::parse(key).map(Side::WinnerOf).ok_or_else(|| {
            broken(
                format!("{place}.winner_of"),
                "is the key of another match of the bracket",
            )
        }),
        _ => Err(broken(place, "give pool and rank, or winner_of")),
    }
}

/// The bracket of the body of a request: a copy of the template it names, or matches of the
/// organizer's own in their form. What they refer to comes next, with the status
/// ([`check_set`]).
pub(crate) fn choose(choice: &Choice, templates: &[Template]) -> Result<Bracket, BracketError> {
    match choice {
        Choice::Template(name) => {
            if Slug::parse(name).is_none() {
                return Err(broken("template", TEMPLATE_RULE));
            }
            templates
                .iter()
                .find(|template| template.name.as_str() == name.as_str())
                .map(|template| Bracket {
                    template: Some(template.name.clone()),
                    matches: template.matches.clone(),
                })
                .ok_or_else(|| broken("template", "names no bracket template of txapela"))
        }
        Choice::Matches(entries) => Ok(Bracket {
            template: None,
            matches: parse(entries)?,
        }),
    }
}

/// Checks that `bracket` can be set on a series whose pools are `pools`, in this order: the status
/// (409), then the bracket against the pools ([`check`], 422).
pub(crate) fn check_set(
    status: Status,
    bracket: &Bracket,
    pools: &[Pool],
) -> Result<(), BracketError> {
    status.check_pools()?;
    check(&bracket.matches, pools)
}

/// Checks that the bracket of a series can be removed: while the tournament is `pools`.
pub(crate) fn check_removal(status: Status) -> Result<(), BracketError> {
    status.check_pools()?;
    Ok(())
}

/// Checks the matches of a bracket against the pools of a series: its pool ranks, then how the
/// winners move on to the final.
pub(crate) fn check(matches: &[BracketMatch], pools: &[Pool]) -> Result<(), BracketError> {
    check_ranks(matches, pools)?;
    check_tree(matches)
}

/// Every pool rank names a pool of the series that holds that rank, no pool rank comes twice, and
/// every pool sends at least one team. A series not drawn yet has no pools: every rank fails.
fn check_ranks(matches: &[BracketMatch], pools: &[Pool]) -> Result<(), BracketError> {
    if pools.is_empty() {
        return Err(broken(
            "matches",
            "the series has no pools yet: a bracket is set once the series is drawn",
        ));
    }
    let mut taken: HashSet<(PoolName, i64)> = HashSet::new();
    for (at, game) in matches.iter().enumerate() {
        for (index, side) in game.sides.iter().enumerate() {
            let Side::Rank { pool, rank } = side else {
                continue;
            };
            let place = format!("matches[{at}].sides[{index}]");
            let Some(found) = pools.iter().find(|candidate| candidate.name == *pool) else {
                return Err(broken(
                    format!("{place}.pool"),
                    "names no pool of the series",
                ));
            };
            let held = usize::try_from(*rank).is_ok_and(|rank| rank <= found.teams.len());
            if !held {
                return Err(broken(
                    format!("{place}.rank"),
                    "is beyond the teams of its pool",
                ));
            }
            if !taken.insert((*pool, *rank)) {
                return Err(broken(
                    place,
                    "takes a pool rank that another side takes already",
                ));
            }
        }
    }
    if let Some(pool) = pools
        .iter()
        .find(|pool| !taken.iter().any(|(name, _)| *name == pool.name))
    {
        return Err(broken(
            "matches",
            format!(
                "no side takes a team of pool {}: every pool of the series sends at least one \
                 team to the bracket",
                pool.name
            ),
        ));
    }
    Ok(())
}

/// The winners move on to one final: every `winner_of` names another match, exactly one match is
/// the final and no side takes its winner, a match takes the winners of earlier phases only (a
/// barrage also those of other barrages), every match but the final sends its winner to exactly
/// one side, and no matches take each other's winners in a cycle.
fn check_tree(matches: &[BracketMatch]) -> Result<(), BracketError> {
    let positions: HashMap<&MatchKey, usize> = matches
        .iter()
        .enumerate()
        .map(|(at, game)| (&game.key, at))
        .collect();
    let winner_place = |at: usize, index: usize| format!("matches[{at}].sides[{index}].winner_of");
    // Each side that takes a winner: (its match, its index, the match whose winner it takes).
    let mut links = Vec::new();
    for (at, game) in matches.iter().enumerate() {
        for (index, side) in game.sides.iter().enumerate() {
            let Side::WinnerOf(key) = side else {
                continue;
            };
            match positions.get(key) {
                None => {
                    return Err(broken(
                        winner_place(at, index),
                        "names no match of the bracket",
                    ));
                }
                Some(&source) if source == at => {
                    return Err(broken(winner_place(at, index), "names its own match"));
                }
                Some(&source) => links.push((at, index, source)),
            }
        }
    }
    let finals: Vec<usize> = matches
        .iter()
        .enumerate()
        .filter(|(_, game)| game.phase == Phase::Final)
        .map(|(at, _)| at)
        .collect();
    let &[last] = finals.as_slice() else {
        return Err(broken(
            "matches",
            format!(
                "holds exactly one match whose phase is final, not {}",
                finals.len()
            ),
        ));
    };
    // The match that takes the winner of each match.
    let mut next: Vec<Option<usize>> = vec![None; matches.len()];
    for (at, index, source) in links {
        if source == last {
            return Err(broken(
                winner_place(at, index),
                "names the final, whose winner wins the series",
            ));
        }
        let (phase, earlier) = (matches[at].phase, matches[source].phase);
        if earlier > phase || (earlier == phase && phase != Phase::Barrage) {
            return Err(broken(
                winner_place(at, index),
                "names a match of the same or a later phase: a match takes the winners of earlier \
                 phases, and only a barrage the winner of another barrage",
            ));
        }
        if next[source].replace(at).is_some() {
            return Err(broken(
                winner_place(at, index),
                "names a match whose winner another side takes already",
            ));
        }
    }
    if let Some(at) = (0..matches.len()).find(|&at| at != last && next[at].is_none()) {
        return Err(broken(
            format!("matches[{at}]"),
            "sends its winner to no match: every match but the final sends its winner to exactly \
             one later match",
        ));
    }
    let reaches_final = |start: usize| {
        let mut current = start;
        for _ in 0..matches.len() {
            if current == last {
                return true;
            }
            match next[current] {
                Some(following) => current = following,
                None => return false,
            }
        }
        current == last
    };
    if let Some(at) = (0..matches.len()).find(|&at| !reaches_final(at)) {
        return Err(broken(
            format!("matches[{at}]"),
            "its winner never reaches the final: these matches take each other's winners",
        ));
    }
    Ok(())
}

/// A bracket that txapela ships, which the organizer copies to a series.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Template {
    /// Its name, in the form of a slug.
    pub(crate) name: Slug,
    pub(crate) matches: Vec<BracketMatch>,
}

/// A pool that a template fits, derived from its matches: the template takes ranks of it, so the
/// pool holds at least its highest rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fit {
    pub(crate) pool: PoolName,
    pub(crate) min_teams: i64,
}

impl Template {
    /// The pools the template fits, by name: the pools its sides take ranks of, each holding at
    /// least the highest rank taken. Derived from the matches, never written beside them, so
    /// that they always agree.
    pub(crate) fn fits(&self) -> Vec<Fit> {
        let mut fits: BTreeMap<PoolName, i64> = BTreeMap::new();
        for side in self.matches.iter().flat_map(|game| &game.sides) {
            if let Side::Rank { pool, rank } = side {
                let least = fits.entry(*pool).or_insert(*rank);
                *least = (*least).max(*rank);
            }
        }
        fits.into_iter()
            .map(|(pool, min_teams)| Fit { pool, min_teams })
            .collect()
    }
}

/// A template as `bracket_templates.json` writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateEntry {
    name: String,
    matches: Vec<Entry>,
}

/// The shipped templates do not parse: a bug of `bracket_templates.json`, which the unit tests
/// catch before it ships.
#[derive(Debug)]
pub(crate) enum TemplatesError {
    /// The file is not a JSON list of templates.
    Json(serde_json::Error),
    /// The name of the template `at` is not in the form of a slug.
    Name { at: usize },
    /// The matches of the template `at` break a rule of their form.
    Matches { at: usize, error: BracketError },
}

impl fmt::Display for TemplatesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "bracket_templates.json: {error}"),
            Self::Name { at } => {
                write!(
                    f,
                    "bracket_templates.json: templates[{at}].name: {TEMPLATE_RULE}"
                )
            }
            Self::Matches { at, error } => {
                write!(f, "bracket_templates.json: templates[{at}].{error}")
            }
        }
    }
}

impl std::error::Error for TemplatesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Matches { error, .. } => Some(error),
            Self::Name { .. } => None,
        }
    }
}

impl From<serde_json::Error> for TemplatesError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// The templates that txapela ships, by name, each in the form of a bracket ([`parse`]).
pub(crate) fn templates() -> Result<Vec<Template>, TemplatesError> {
    let entries: Vec<TemplateEntry> = serde_json::from_str(TEMPLATES)?;
    let mut templates = entries
        .into_iter()
        .enumerate()
        .map(|(at, entry)| {
            let name = Slug::parse(&entry.name).ok_or(TemplatesError::Name { at })?;
            let matches =
                parse(&entry.matches).map_err(|error| TemplatesError::Matches { at, error })?;
            Ok(Template { name, matches })
        })
        .collect::<Result<Vec<_>, TemplatesError>>()?;
    templates.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(templates)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        Bracket, BracketError, Choice, Entry, Fit, MAX_MATCHES, MatchKey, SideEntry, check,
        check_removal, check_set, choose, parse, templates,
    };
    use crate::domain::pool::{Pool, PoolName, example_pools};
    use crate::domain::slug::Slug;
    use crate::domain::status::{NotInPools, Status};

    fn rank(pool: &str, rank: i64) -> SideEntry {
        SideEntry {
            pool: Some(pool.to_owned()),
            rank: Some(rank),
            winner_of: None,
        }
    }

    fn winner(key: &str) -> SideEntry {
        SideEntry {
            winner_of: Some(key.to_owned()),
            ..SideEntry::default()
        }
    }

    fn entry(key: &str, phase: &str, sides: Vec<SideEntry>) -> Entry {
        Entry {
            key: key.to_owned(),
            phase: phase.to_owned(),
            sides,
        }
    }

    /// Pools A, B… of the given sizes, their teams numbered from 101.
    fn pools(sizes: &[i64]) -> Vec<Pool> {
        let mut number = 100;
        let teams: Vec<Vec<i64>> = sizes
            .iter()
            .map(|&size| {
                (0..size)
                    .map(|_| {
                        number += 1;
                        number
                    })
                    .collect()
            })
            .collect();
        let teams: Vec<&[i64]> = teams.iter().map(Vec::as_slice).collect();
        example_pools(&teams)
    }

    /// Semi-finals for one pool of four: SF1 A1-A4, SF2 A2-A3, then the final.
    fn semis() -> Vec<Entry> {
        vec![
            entry("SF1", "semi_final", vec![rank("A", 1), rank("A", 4)]),
            entry("SF2", "semi_final", vec![rank("A", 2), rank("A", 3)]),
            entry("F", "final", vec![winner("SF1"), winner("SF2")]),
        ]
    }

    /// [`semis`] after `change`.
    fn semis_with(change: impl FnOnce(&mut [Entry])) -> Vec<Entry> {
        let mut entries = semis();
        change(&mut entries);
        entries
    }

    /// The problem of matches checked against pools of `sizes`, or none.
    fn problem(entries: &[Entry], sizes: &[i64]) -> Option<String> {
        parse(entries)
            .and_then(|matches| check(&matches, &pools(sizes)))
            .err()
            .map(|error| error.to_string())
    }

    fn template(name: &str) -> super::Template {
        templates()
            .expect("should parse the shipped templates")
            .into_iter()
            .find(|template| template.name.as_str() == name)
            .expect("should be a shipped template")
    }

    #[test]
    fn keys_are_an_uppercase_letter_then_uppercase_letters_or_digits() {
        for key in ["F", "B1", "QF1", "SF2", "ABCDEFGH", "X0"] {
            assert_eq!(
                MatchKey::parse(key).map(|key| key.as_str().to_owned()),
                Some(key.to_owned()),
                "{key:?} is a key"
            );
        }
        for key in ["", "qf1", "1QF", "QF-1", "QF 1", "ABCDEFGHI", "É", "Qf1"] {
            assert_eq!(MatchKey::parse(key), None, "{key:?} is not a key");
        }
    }

    #[test]
    fn txapela_ships_the_two_examples_of_the_issue_by_name() {
        let shipped = templates().expect("should parse the shipped templates");
        assert_eq!(
            shipped
                .iter()
                .map(|template| template.name.as_str())
                .collect::<Vec<_>>(),
            ["one-pool-of-six", "two-pools-of-four"],
            "by name"
        );
        let copy = |name: &str| {
            Bracket {
                template: None,
                matches: template(name).matches,
            }
            .to_value()
        };
        let a = |rank: i64| json!({ "pool": "A", "rank": rank });
        let b = |rank: i64| json!({ "pool": "B", "rank": rank });
        let won = |key: &str| json!({ "winner_of": key });
        assert_eq!(
            copy("two-pools-of-four"),
            json!({ "matches": [
                { "key": "QF1", "phase": "quarter_final", "sides": [a(1), b(4)] },
                { "key": "QF2", "phase": "quarter_final", "sides": [b(2), a(3)] },
                { "key": "QF3", "phase": "quarter_final", "sides": [b(1), a(4)] },
                { "key": "QF4", "phase": "quarter_final", "sides": [a(2), b(3)] },
                { "key": "SF1", "phase": "semi_final", "sides": [won("QF1"), won("QF2")] },
                { "key": "SF2", "phase": "semi_final", "sides": [won("QF3"), won("QF4")] },
                { "key": "F", "phase": "final", "sides": [won("SF1"), won("SF2")] },
            ] }),
            "two pools of four: quarter-finals, semi-finals and the final"
        );
        assert_eq!(
            copy("one-pool-of-six"),
            json!({ "matches": [
                { "key": "B1", "phase": "barrage", "sides": [a(3), a(6)] },
                { "key": "B2", "phase": "barrage", "sides": [a(4), a(5)] },
                { "key": "SF1", "phase": "semi_final", "sides": [a(1), won("B2")] },
                { "key": "SF2", "phase": "semi_final", "sides": [a(2), won("B1")] },
                { "key": "F", "phase": "final", "sides": [won("SF1"), won("SF2")] },
            ] }),
            "one pool of six: ranks 1 and 2 wait in the semi-finals for the winners of 3-6 and 4-5"
        );
    }

    #[test]
    fn every_shipped_template_fits_the_pools_it_derives_and_no_fewer() {
        let a = PoolName::parse("A").expect("should be pool A");
        let b = PoolName::parse("B").expect("should be pool B");
        let fit = |pool, min_teams| Fit { pool, min_teams };
        assert_eq!(
            template("two-pools-of-four").fits(),
            vec![fit(a, 4), fit(b, 4)],
            "ranks 1 to 4 of pools A and B"
        );
        assert_eq!(
            template("one-pool-of-six").fits(),
            vec![fit(a, 6)],
            "ranks 1 to 6 of pool A"
        );
        for template in templates().expect("should parse the shipped templates") {
            let fits = template.fits();
            assert!(
                fits.iter()
                    .zip(0..)
                    .all(|(fit, index)| PoolName::from_index(index) == Some(fit.pool)),
                "{}: pools A, B… without a gap",
                template.name
            );
            let sizes: Vec<i64> = fits.iter().map(|fit| fit.min_teams).collect();
            assert_eq!(
                check(&template.matches, &pools(&sizes)),
                Ok(()),
                "{} checks against the pools it fits",
                template.name
            );
            let larger: Vec<i64> = sizes.iter().map(|size| size + 1).collect();
            assert_eq!(
                check(&template.matches, &pools(&larger)),
                Ok(()),
                "{} fits larger pools too",
                template.name
            );
            let mut smaller = sizes.clone();
            smaller[0] -= 1;
            assert!(
                check(&template.matches, &pools(&smaller)).is_err(),
                "{} needs every rank it takes",
                template.name
            );
            let mut more = sizes.clone();
            more.push(4);
            assert!(
                check(&template.matches, &pools(&more)).is_err(),
                "{}: one more pool would send no team",
                template.name
            );
        }
    }

    #[test]
    fn a_template_is_copied_with_its_name() {
        let shipped = templates().expect("should parse the shipped templates");
        let copied = choose(&Choice::Template("two-pools-of-four".to_owned()), &shipped)
            .expect("should copy the template");
        assert_eq!(
            copied.template,
            Slug::parse("two-pools-of-four"),
            "the series remembers the template"
        );
        assert_eq!(
            copied.matches,
            template("two-pools-of-four").matches,
            "a copy of its matches"
        );
        for (name, detail) in [
            (
                "three-pools-of-four",
                "template: names no bracket template of txapela",
            ),
            (
                "Two Pools",
                "template: 3 to 64 characters among a-z, 0-9 and single hyphens, starting and \
                 ending with a letter or a digit",
            ),
        ] {
            let found = choose(&Choice::Template(name.to_owned()), &shipped)
                .map_err(|error| error.to_string());
            assert_eq!(found, Err(detail.to_owned()), "{name:?}");
        }
    }

    #[test]
    fn a_bracket_of_the_organizer_s_own_has_no_template() {
        let own = choose(&Choice::Matches(semis()), &[]).expect("should read the matches");
        assert_eq!(own.template, None, "no template");
        assert_eq!(own.matches.len(), 3, "its three matches");
        assert_eq!(problem(&semis(), &[4]), None, "fits one pool of four");
    }

    #[test]
    fn the_form_of_a_match_is_named_by_its_index_never_by_its_value() {
        let with_side = |side: SideEntry| semis_with(|entries| entries[1].sides[1] = side);
        let phase_rule = "matches[2].phase: is barrage, quarter_final, semi_final or final: a \
                          bracket holds no pool match";
        let two_sides = "matches[0].sides: holds the two sides of the match";
        let one_form = "matches[1].sides[1]: give pool and rank, or winner_of";
        let cases = [
            (
                semis_with(|entries| entries[0].key = "qf9z".to_owned()),
                "matches[0].key: 1 to 8 characters, an uppercase letter then uppercase letters or \
                 digits",
            ),
            (
                semis_with(|entries| entries[1].key = "SF1".to_owned()),
                "matches[1].key: another match of the bracket has this key",
            ),
            (
                semis_with(|entries| entries[2].phase = "pool".to_owned()),
                phase_rule,
            ),
            (
                semis_with(|entries| entries[2].phase = "third_place".to_owned()),
                phase_rule,
            ),
            (
                semis_with(|entries| {
                    entries[0].sides.pop();
                }),
                two_sides,
            ),
            (
                semis_with(|entries| entries[0].sides.push(rank("A", 2))),
                two_sides,
            ),
            (
                with_side(SideEntry {
                    winner_of: Some("SF1".to_owned()),
                    ..rank("A", 3)
                }),
                one_form,
            ),
            (with_side(SideEntry::default()), one_form),
            (
                with_side(SideEntry {
                    rank: None,
                    ..rank("A", 3)
                }),
                one_form,
            ),
            (
                with_side(rank("q", 3)),
                "matches[1].sides[1].pool: is one uppercase letter, A to Z",
            ),
            (
                with_side(rank("A", 0)),
                "matches[1].sides[1].rank: is an integer from 1",
            ),
            (
                with_side(winner("zz-9")),
                "matches[1].sides[1].winner_of: is the key of another match of the bracket",
            ),
        ];
        for (entries, detail) in cases {
            let found = parse(&entries)
                .map(|_| ())
                .map_err(|error| error.to_string());
            assert_eq!(found, Err(detail.to_owned()), "{detail}");
            let found = found.expect_err("should break a rule");
            for value in ["qf9z", "third_place", "zz-9", "\"q\""] {
                assert!(
                    !found.contains(value),
                    "{found} quotes no value of the body"
                );
            }
        }
    }

    #[test]
    fn a_bracket_holds_at_most_255_matches() {
        let many = |count: usize| -> Vec<Entry> {
            (1..=count)
                .map(|n| {
                    entry(
                        &format!("M{n}"),
                        "barrage",
                        vec![rank("A", 1), rank("A", 2)],
                    )
                })
                .collect()
        };
        assert_eq!(
            parse(&many(MAX_MATCHES)).map(|matches| matches.len()),
            Ok(MAX_MATCHES),
            "255 matches have their form"
        );
        assert_eq!(
            parse(&many(MAX_MATCHES + 1)).map_err(|error| error.to_string()),
            Err("matches: holds at most 255 matches".to_owned()),
            "one more"
        );
    }

    #[test]
    fn every_rank_exists_once_and_every_pool_sends_a_team() {
        let mut beyond = semis();
        beyond[0].sides[1] = rank("A", 5);
        let mut missing = semis();
        missing[1].sides[0] = rank("C", 1);
        let mut twice = semis();
        twice[1].sides[1] = rank("A", 1);
        for (entries, sizes, detail) in [
            (
                beyond,
                &[4][..],
                "matches[0].sides[1].rank: is beyond the teams of its pool",
            ),
            (
                missing,
                &[4, 4],
                "matches[1].sides[0].pool: names no pool of the series",
            ),
            (
                twice,
                &[4],
                "matches[1].sides[1]: takes a pool rank that another side takes already",
            ),
            (
                semis(),
                &[4, 4],
                "matches: no side takes a team of pool B: every pool of the series sends at \
                 least one team to the bracket",
            ),
            (
                semis(),
                &[],
                "matches: the series has no pools yet: a bracket is set once the series is drawn",
            ),
        ] {
            assert_eq!(
                problem(&entries, sizes).as_deref(),
                Some(detail),
                "{detail}"
            );
        }
        assert_eq!(problem(&semis(), &[6]), None, "ranks 5 and 6 stay home");
    }

    #[test]
    fn winners_move_on_to_one_final() {
        let cases = [
            (
                semis_with(|entries| entries[2].sides[1] = winner("SF3")),
                "matches[2].sides[1].winner_of: names no match of the bracket",
            ),
            (
                semis_with(|entries| entries[2].sides[1] = winner("F")),
                "matches[2].sides[1].winner_of: names its own match",
            ),
            (
                semis_with(|entries| entries[2].phase = "semi_final".to_owned()),
                "matches: holds exactly one match whose phase is final, not 0",
            ),
            (
                semis_with(|entries| entries[1].phase = "final".to_owned()),
                "matches: holds exactly one match whose phase is final, not 2",
            ),
            (
                semis_with(|entries| {
                    entries[0].sides[1] = winner("F");
                    entries[2].sides[0] = rank("A", 4);
                }),
                "matches[0].sides[1].winner_of: names the final, whose winner wins the series",
            ),
            (
                semis_with(|entries| {
                    entries[0].phase = "quarter_final".to_owned();
                    entries[0].sides[1] = winner("SF2");
                    entries[2].sides[1] = rank("A", 4);
                }),
                "matches[0].sides[1].winner_of: names a match of the same or a later phase: a \
                 match takes the winners of earlier phases, and only a barrage the winner of \
                 another barrage",
            ),
            (
                semis_with(|entries| {
                    entries[0].sides[1] = winner("SF2");
                    entries[2].sides[1] = rank("A", 4);
                }),
                "matches[0].sides[1].winner_of: names a match of the same or a later phase: a \
                 match takes the winners of earlier phases, and only a barrage the winner of \
                 another barrage",
            ),
            (
                semis_with(|entries| entries[2].sides[1] = winner("SF1")),
                "matches[2].sides[1].winner_of: names a match whose winner another side takes \
                 already",
            ),
            (
                semis_with(|entries| entries[2].sides[1] = rank("A", 5)),
                "matches[1]: sends its winner to no match: every match but the final sends its \
                 winner to exactly one later match",
            ),
        ];
        for (entries, detail) in cases {
            assert_eq!(problem(&entries, &[5]).as_deref(), Some(detail), "{detail}");
        }
    }

    #[test]
    fn a_barrage_takes_the_winner_of_another_barrage_but_never_in_a_cycle() {
        let ladder = vec![
            entry("B1", "barrage", vec![rank("A", 3), rank("A", 4)]),
            entry("B2", "barrage", vec![rank("A", 2), winner("B1")]),
            entry("F", "final", vec![rank("A", 1), winner("B2")]),
        ];
        assert_eq!(problem(&ladder, &[4]), None, "a ladder of barrages");
        let cycle = {
            let mut entries = semis();
            entries.push(entry("B1", "barrage", vec![rank("A", 5), winner("B2")]));
            entries.push(entry("B2", "barrage", vec![rank("A", 6), winner("B1")]));
            entries
        };
        assert_eq!(
            problem(&cycle, &[6]).as_deref(),
            Some(
                "matches[3]: its winner never reaches the final: these matches take each other's \
                 winners"
            ),
            "B1 and B2 each send their winner to the other"
        );
    }

    #[test]
    fn the_status_comes_before_the_bracket() {
        let bracket = choose(&Choice::Matches(semis()), &[]).expect("should read the matches");
        assert_eq!(
            check_set(Status::Pools, &bracket, &pools(&[4])),
            Ok(()),
            "in pools"
        );
        for status in [Status::Registration, Status::Finals, Status::Finished] {
            assert_eq!(
                check_set(status, &bracket, &[]),
                Err(BracketError::NotInPools(NotInPools(status))),
                "{status:?}: the status first, even without pools"
            );
            assert_eq!(
                check_removal(status),
                Err(BracketError::NotInPools(NotInPools(status))),
                "{status:?}: no removal"
            );
        }
        assert_eq!(check_removal(Status::Pools), Ok(()), "removed in pools");
    }

    #[test]
    fn a_stored_bracket_reads_back_and_a_corrupt_one_does_not() {
        let shipped = templates().expect("should parse the shipped templates");
        for bracket in [
            choose(&Choice::Template("one-pool-of-six".to_owned()), &shipped)
                .expect("should copy the template"),
            choose(&Choice::Matches(semis()), &[]).expect("should read the matches"),
        ] {
            let text = bracket.to_value().to_string();
            assert_eq!(
                Bracket::from_stored(&text),
                Some(bracket.clone()),
                "{text} reads back"
            );
        }
        assert_eq!(
            Bracket::default().to_value(),
            json!({ "matches": [] }),
            "no template, no matches"
        );
        for text in [
            "",
            "[]",
            "{}",
            r#"{"matches":[],"teams":[]}"#,
            r#"{"template":"Two Pools","matches":[]}"#,
            r#"{"matches":[{"key":"f","phase":"final","sides":[]}]}"#,
        ] {
            assert_eq!(Bracket::from_stored(text), None, "{text:?} is no bracket");
        }
    }
}
