# Routes

Every route of txapela. API routes live under `/api/v1`; only the landing page lives outside it. "Organizer" routes
need `Authorization: Bearer <organizer token>` (see [API conventions](api.md#authentication)).
[`openapi.json`](../../openapi.json) describes the bodies, responses and errors of each route.

## Service

| Method | Path                   | Who    | Description                                                       |
| ------ | ---------------------- | ------ | ----------------------------------------------------------------- |
| `GET`  | `/`                    | public | Landing page (HTML): what txapela is, live status                 |
| `GET`  | `/api/v1/health`       | public | Liveness check: `{"status":"ok"}`                                 |
| `GET`  | `/api/v1/openapi.json` | public | The OpenAPI 3.1 contract: the committed `openapi.json`, unchanged |

## Tournaments

| Method   | Path                        | Who       | Description                                                                      |
| -------- | --------------------------- | --------- | -------------------------------------------------------------------------------- |
| `GET`    | `/api/v1/tournaments`       | public    | Tournaments by first match date, then slug; drafts with the organizer token only |
| `POST`   | `/api/v1/tournaments`       | organizer | Create a tournament, as a draft: 201, `Location`, the tournament                 |
| `GET`    | `/api/v1/tournaments/:slug` | public    | A tournament; a draft answers 404 without the organizer token                    |
| `PATCH`  | `/api/v1/tournaments/:slug` | organizer | Change a tournament: partial body, checked on the merged state                   |
| `DELETE` | `/api/v1/tournaments/:slug` | organizer | Delete a draft with its courts, specialties, series, teams and players: 204      |

## Series and teams

| Method   | Path                                         | Who       | Description                                                                |
| -------- | -------------------------------------------- | --------- | -------------------------------------------------------------------------- |
| `GET`    | `/api/v1/tournaments/:slug/series`           | public    | Series by position, then slug; 404 for a draft without the organizer token |
| `POST`   | `/api/v1/tournaments/:slug/series`           | organizer | Create a series, in draft or registration: 201, `Location`, the series     |
| `GET`    | `/api/v1/tournaments/:slug/series/:series`   | public    | A series, with the target score of its specialty                           |
| `PATCH`  | `/api/v1/tournaments/:slug/series/:series`   | organizer | Change a series: partial body, checked on the merged state and its teams   |
| `DELETE` | `/api/v1/tournaments/:slug/series/:series`   | organizer | Delete a series without teams, in draft or registration: 204               |
| `GET`    | `/api/v1/tournaments/:slug/teams`            | public    | Teams by number; licences, contacts, dates and fees for the organizer only |
| `POST`   | `/api/v1/tournaments/:slug/teams`            | organizer | Register a team, in draft or registration: 201, `Location`, the team       |
| `GET`    | `/api/v1/tournaments/:slug/teams/:number`    | public    | A team, in the same two views                                              |
| `PATCH`  | `/api/v1/tournaments/:slug/teams/:number`    | organizer | Change the players, fee or status of a team                                |
| `DELETE` | `/api/v1/tournaments/:slug/teams/:number`    | organizer | Delete a team with its players, in draft or registration: 204              |

## Pools, matches and standings

Paths start with `/api/v1/tournaments/:slug/series/:series`.

| Method | Path                                 | Who       | Description                                                                  |
| ------ | ------------------------------------ | --------- | ---------------------------------------------------------------------------- |
| `POST` | `/draw`                              | organizer | Draw the pools, in pools, until the first result: 201, `Location`, the pools |
| `GET`  | `/pools`                             | public    | Pools by name, their teams in seed order; empty until the draw               |
| `POST` | `/pools/:pool/teams`                 | organizer | Move a team into the pool, until the first result: the pools                 |
| `PUT`  | `/pools/:pool/tiebreak`              | organizer | Order the teams of a pool, for teams level on points and goal average        |
| `GET`  | `/matches`                           | public    | Matches by pool, then number; empty until the draw                           |
| `GET`  | `/pools/:pool/matches/:match`        | public    | A match, its teams, state, score and slot                                    |
| `PUT`  | `/pools/:pool/matches/:match/result` | organizer | Record or correct the result of a match, in pools: the match                 |
| `GET`  | `/standings`                         | public    | The standings of each pool, computed from its matches                        |

## Calendar

| Method   | Path                                                                       | Who       | Description                                                                 |
| -------- | -------------------------------------------------------------------------- | --------- | --------------------------------------------------------------------------- |
| `POST`   | `/api/v1/tournaments/:slug/slots`                                          | organizer | Define slots in bulk, once out of draft: how many were added and kept       |
| `PUT`    | `/api/v1/tournaments/:slug/slots/:court/:date/:time`                       | organizer | Add one slot, once out of draft: 201 when new, 200 when it exists, the slot |
| `DELETE` | `/api/v1/tournaments/:slug/slots/:court/:date/:time`                       | organizer | Remove one slot that holds no match, once out of draft: 204                 |
| `PUT`    | `/api/v1/tournaments/:slug/series/:series/pools/:pool/matches/:match/slot` | organizer | Place a match on a free slot, or move it there, in pools: the match         |
| `DELETE` | `/api/v1/tournaments/:slug/series/:series/pools/:pool/matches/:match/slot` | organizer | Remove a match from its slot, in pools: the match, still scheduled          |
| `GET`    | `/api/v1/tournaments/:slug/calendar`                                       | public    | Every slot by ISO week with its match; `?week=YYYY-Www` keeps one week      |

## Brackets

| Method   | Path                                               | Who       | Description                                                                         |
| -------- | -------------------------------------------------- | --------- | ----------------------------------------------------------------------------------- |
| `GET`    | `/api/v1/bracket-templates`                        | public    | The bracket templates of txapela, by name, with the pools each one fits; no token   |
| `GET`    | `/api/v1/tournaments/:slug/series/:series/bracket` | public    | The bracket of a series; empty `matches` until the organizer sets one               |
| `PUT`    | `/api/v1/tournaments/:slug/series/:series/bracket` | organizer | Set or replace the bracket, from a template or of the organizer's own, in pools     |
| `DELETE` | `/api/v1/tournaments/:slug/series/:series/bracket` | organizer | Remove the bracket of a series, in pools: 204, also when it has none                |
