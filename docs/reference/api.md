# API conventions

The rules every route of `/api/v1` shares. [`openapi.json`](../../openapi.json) describes each route, body and response;
[Routes](routes.md) lists the routes.

## Base URLs

| Environment | Base URL                                  |
| ----------- | ----------------------------------------- |
| Production  | `https://txapela.pilotariak.com/api/v1`   |
| Local       | `http://localhost:8793/api/v1`            |

A breaking change goes to `/api/v2`, while `/api/v1` keeps working.

## Authentication

| Request                                   | Write routes | Read routes                                                        |
| ----------------------------------------- | ------------ | ------------------------------------------------------------------ |
| No `Authorization` header                 | 401          | Public view: no draft, no organizer-only field                     |
| `Authorization: Bearer <organizer token>` | Allowed      | Drafts included; on the teams routes, the organizer view of a team |
| Any other `Authorization` header          | 401          | 401                                                                |

The organizer view of a team adds the licences and contacts of its players, its registration date and whether its
fee is paid. Pools, matches, standings and the calendar show the public view of a team to every caller, the organizer
included.

The scheme is case-insensitive, and the token is an RFC 6750 `b64token`. A 401 carries `WWW-Authenticate: Bearer`.
`GET /api/v1/health`, `GET /api/v1/openapi.json` and `GET /api/v1/bracket-templates` read no `Authorization` header.

## Requests

- Bodies are JSON, at most 16384 bytes, with `snake_case` field names.
- An unknown field, a `null`, a body that is not JSON or a broken rule answers 422 `invalid-request`.
- A `PATCH` takes a partial body: absent fields keep their value. `courts`, `specialties` and `players` are replaced
  whole.
- Text values are trimmed. Integers stay at most 2^53 - 1.

## Responses

- Every `/api/` response sends `Cache-Control: private, no-store` and `Vary: Origin`.
- Creating a tournament, a series or a team, and drawing the pools, answer 201 with a `Location` header. A deletion
  answers 204.
- CORS answers the origins of `ALLOWED_ORIGINS` only: `https://kancha.pilotariak.com` in production.

## Formats

| Value        | Format                                                                                   | Example                  |
| ------------ | ---------------------------------------------------------------------------------------- | ------------------------ |
| Date         | Civil date `YYYY-MM-DD`, in Europe/Paris                                                 | `2027-04-10`             |
| Time         | Time of day `HH:MM`, in Europe/Paris                                                     | `14:00`                  |
| Week         | ISO week `YYYY-Www`                                                                      | `2027-W14`               |
| Slug         | 3 to 64 of `a-z`, `0-9` and single hyphens, starting and ending with a letter or a digit | `open-de-printemps-2027` |
| Team number  | Decimal digits without a leading zero, inside the number block of the team's series      | `101`                    |
| Number block | A multiple of 100 from 100 to 9900; block 100 holds the numbers 100 to 199               | `100`                    |
| Pool         | One uppercase letter, A to Z                                                             | `A`                      |
| Match        | Its number within the pool, from 1                                                       | `1`                      |
| Bracket key  | 1 to 8 characters, an uppercase letter then uppercase letters or digits                  | `QF1`                    |
| Template     | A bracket template name, in the form of a slug                                           | `two-pools-of-four`      |
| Court        | Its position in the tournament's `courts`, from 1                                        | `2`                      |
| Money        | Integer cents, at least 0                                                                | `2000`                   |

## Values

| Field                       | Values                                                           |
| --------------------------- | ---------------------------------------------------------------- |
| `aire`                      | `fronton`, `mur_a_gauche`, `trinquet`                            |
| `specialty`                 | `paleta_gomme_creuse`, `paleta_gomme_pleine`                     |
| `status`                    | `draft`, `registration`, `pools`, `finals`, `finished`           |
| `ranking`                   | `points_then_goal_average`                                       |
| team `status`               | `registered`, `withdrawn`                                        |
| match `phase`               | `pool`, then a bracket `phase`; extensible (`x-extensible-enum`) |
| bracket `phase`             | `barrage`, `quarter_final`, `semi_final`, `final`                |
| match `state`               | `scheduled`, `played`, `forfeit`, `postponed`; extensible too    |
| `days` of a slot definition | `monday` to `sunday`                                             |

Defaults: points `{"win": 3, "loss": 1, "forfeit": 0}`, ranking `points_then_goal_average`, team `fee_paid` `false`.
A bulk slot definition holds at most 1000 slots, and a bracket at most 255 matches.

A side of a bracket match is `{"pool": "A", "rank": 1}` or `{"winner_of": "QF1"}`: never a team, and never the loser
of a match, so a bracket has no third-place match. A problem in a bracket names its place by index, such as
`matches[3].sides[1].rank`, never by the key, pool or template name sent.

## Problem types

Errors are `application/problem+json` (RFC 9457), with a stable `type`,
`https://txapela.pilotariak.com/problems/<name>`. A type is never renamed: map it to a message. The `detail` is for
developers, in English: it names the field and the rule, never a value of the body.

| Type                  | Status | When                                                                                                       |
| --------------------- | ------ | ---------------------------------------------------------------------------------------------------------- |
| `unauthorized`        | 401    | No organizer token, a malformed or wrong one, or no valid secret                                           |
| `not-found`           | 404    | Unknown path under `/api/`, unknown slug, series, team, pool, match or court, or a draft without the token |
| `method-not-allowed`  | 405    | Another method on a known path                                                                             |
| `slug-taken`          | 409    | Another tournament has this slug, or another series of the tournament                                      |
| `not-a-draft`         | 409    | Changing aire, specialties, points, ranking or courts, or deleting, outside draft                          |
| `invalid-transition`  | 409    | A status change other than one step forward                                                                |
| `invalid-request`     | 422    | Body too large, not JSON, unknown field, `null`, or a broken rule                                          |
| `internal`            | 500    | txapela failed                                                                                             |
| `registration-closed` | 409    | A series or team change that needs draft or registration, from `pools` on                                  |
| `series-full`         | 409    | A team beyond the maximum of its series, or a series maximum below its registered teams                    |
| `tournament-full`     | 409    | A team beyond the maximum teams of the tournament                                                          |
| `number-taken`        | 409    | Another team of the tournament has this number                                                             |
| `block-taken`         | 409    | Another series of the tournament has this number block                                                     |
| `series-has-teams`    | 409    | Deleting a series that has teams, or moving its number block                                               |
| `not-in-pools`        | 409    | A draw, a move, a tiebreak, a result, a placement or a bracket write while the tournament is not `pools`   |
| `series-has-results`  | 409    | A draw or a move once the series has a result, played or forfeit                                           |
| `still-a-draft`       | 409    | A write of the slots while the tournament is a draft, whose courts can still change                        |
| `slot-taken`          | 409    | Removing a slot that holds a match, or placing a match on a slot that holds another one                    |

The routes check in this order: 401, then 404, then the body (422), then the status (409), then the rules on the
merged state (422), then the other rows (409).

The source of this list is the `ProblemType` enum of `src/api/problem.rs`.
