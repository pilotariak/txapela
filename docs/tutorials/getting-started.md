# Run your first tournament

In this tutorial, you start txapela on your machine and run a small tournament through its API: you create it, open its
registrations, register four teams, draw a pool, place a match on a court, record its result and read the standings.
It takes about 20 minutes.

Every name, club, venue, licence and email address below is invented. Keep it that way: never put real player data in a
local database you share or in an example.

## Before you start

Follow [Set up your development environment](development-environment.md) first: you need its tools, installed with
`make install`, plus `curl` and `jq`.

## Start txapela

1. Create the tables of the local database:

    ```bash
    make migrate-local
    ```

    This tutorial expects an empty local database: the slugs and team numbers below must be free.

2. Pick a throwaway organizer token, and compute its SHA-256. txapela stores and compares the hash, never the token:

    ```bash
    TOKEN="local-organizer-token"
    HASH=$(printf %s "$TOKEN" | shasum -a 256 | cut -d' ' -f1)
    ```

3. Start the Worker with that hash:

    ```bash
    bun run dev --var ORGANIZER_TOKEN_SHA256:$HASH
    ```

    Wait for `Ready on http://localhost:8793`.

4. In another terminal, set the variables again, and check that txapela answers:

    ```bash
    TOKEN="local-organizer-token"
    BASE=http://localhost:8793/api/v1
    curl -s "$BASE/health"
    ```

    ```json
    {"status":"ok"}
    ```

## Create a tournament

Writes need the organizer token. Try without it first:

```bash
curl -s -X POST "$BASE/tournaments" -H "Content-Type: application/json" -d '{}'
```

```json
{"type":"https://txapela.pilotariak.com/problems/unauthorized","title":"An organizer token is required","status":401}
```

txapela checks the caller before it reads the body. Now create the tournament with the token:

```bash
curl -s -X POST "$BASE/tournaments" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{
  "slug": "open-de-printemps-2027",
  "name": "Open de printemps",
  "organizing_club": "Club Exemple de Pelote",
  "venue": {"name": "Trinquet Exemple", "address": "1 place Exemple, Ville-Exemple", "latitude": 43.0, "longitude": -1.0},
  "aire": "trinquet",
  "courts": [{"name": "Trinquet A"}, {"name": "Trinquet B"}],
  "specialties": [{"specialty": "paleta_gomme_creuse", "target_score": 40}],
  "dates": {"registration_opens": "2027-03-01", "registration_closes": "2027-03-31",
            "first_match": "2027-04-10", "finals": "2027-06-19"},
  "fee_cents": 2000,
  "max_teams": 16
}' | jq -c '{slug, status, points, ranking}'
```

```json
{"slug":"open-de-printemps-2027","status":"draft","points":{"win":3,"loss":1,"forfeit":0},"ranking":"points_then_goal_average"}
```

The tournament is a **draft**, and txapela filled in the default points and ranking. A draft is never public. Without
the token, it does not exist:

```bash
curl -s -o /dev/null -w '%{http_code}\n' "$BASE/tournaments/open-de-printemps-2027"   # 404
```

## Add a series and open the registrations

A series groups the teams of one specialty and level. Its `number_block` gives its teams the numbers 100 to 199:

```bash
curl -s -X POST "$BASE/tournaments/open-de-printemps-2027/series" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{
  "slug": "1re-serie-a", "name": "1re Série A", "specialty": "paleta_gomme_creuse",
  "max_teams": 8, "position": 1, "number_block": 100
}'
```

The series answers with `"target_score":40`, read from its specialty. Move the tournament one step forward:

```bash
curl -s -X PATCH "$BASE/tournaments/open-de-printemps-2027" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"status": "registration"}' | jq .status
```

The status is now `"registration"`, and the tournament is public.

## Register four teams

A team is two players. The licence and the contact are optional, and only the organizer reads them:

```bash
register() {
  curl -s -o /dev/null -w "team $1: %{http_code}\n" -X POST "$BASE/tournaments/open-de-printemps-2027/teams" \
    -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d "{
    \"number\": $1, \"series\": \"1re-serie-a\",
    \"players\": [
      {\"first_name\": \"$2\", \"last_name\": \"Exemple\", \"club\": \"Club Exemple de Pelote\",
       \"licence\": \"LIC-EXEMPLE-$1\", \"contact\": \"team-$1@example.org\"},
      {\"first_name\": \"$3\", \"last_name\": \"Exemple\", \"club\": \"Club Exemple de Pelote\"}
    ]}"
}
register 101 Ane Kepa
register 102 Mattin Peio
register 103 Amaia Beñat
register 104 Eneko Garazi
```

Each line ends with `201`. Compare the two views of team 101:

```bash
curl -s "$BASE/tournaments/open-de-printemps-2027/teams/101" | jq '.players[0]'
curl -s "$BASE/tournaments/open-de-printemps-2027/teams/101" -H "Authorization: Bearer $TOKEN" | jq '.players[0]'
```

The public view shows the name and club. The organizer view adds `licence` and `contact`, and the team adds
`registered_on` and `fee_paid`.

## Draw the pools

Close the registrations by moving to `pools`, then draw the series into pools of four:

```bash
curl -s -X PATCH "$BASE/tournaments/open-de-printemps-2027" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{"status": "pools"}' | jq .status

curl -s -X POST "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/draw" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{"pool_size": 4}' \
  | jq -c '.pools[] | {name, teams: [.teams[].number]}'
```

```json
{"name":"A","teams":[101,102,103,104]}
```

The draw also generated the matches of the pool: every team meets every other team once.

```bash
curl -s "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/matches" \
  | jq -c '.matches[] | {pool, number, round, teams: [.teams[].number], state}'
```

```json
{"pool":"A","number":1,"round":1,"teams":[101,104],"state":"scheduled"}
{"pool":"A","number":2,"round":1,"teams":[102,103],"state":"scheduled"}
{"pool":"A","number":3,"round":2,"teams":[101,103],"state":"scheduled"}
{"pool":"A","number":4,"round":2,"teams":[102,104],"state":"scheduled"}
{"pool":"A","number":5,"round":3,"teams":[101,102],"state":"scheduled"}
{"pool":"A","number":6,"round":3,"teams":[103,104],"state":"scheduled"}
```

## Place a match on a court

Define the slots of the first weekend: court 1 at 10:00 and 14:00, court 2 at 10:00, on Saturday and Sunday. Courts are
numbered in the order of the tournament's `courts`, from 1:

```bash
curl -s -X POST "$BASE/tournaments/open-de-printemps-2027/slots" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{
  "from": "2027-04-10", "to": "2027-04-11", "days": ["saturday", "sunday"],
  "courts": [{"court": 1, "times": ["10:00", "14:00"]}, {"court": 2, "times": ["10:00"]}]
}'
```

```json
{"added":6,"existing":0}
```

Place match A1 on court 1, Saturday at 10:00:

```bash
curl -s -X PUT "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/pools/A/matches/1/slot" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"court": 1, "date": "2027-04-10", "time": "10:00"}' | jq -c .slot
```

```json
{"court":{"number":1,"name":"Trinquet A"},"date":"2027-04-10","time":"10:00"}
```

## Record the result

Team 101 wins 40 to 32. The body names the two teams of the match, and the score in the same order:

```bash
curl -s -X PUT "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/pools/A/matches/1/result" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"teams": [101, 104], "score": [40, 32]}' | jq -c '{state, score}'
```

```json
{"state":"played","score":[40,32]}
```

A score is valid only when one team reaches exactly the target score. Try 41 to 32:

```bash
curl -s -X PUT "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/pools/A/matches/1/result" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"teams": [101, 104], "score": [41, 32]}' | jq .detail
```

```json
"score: one team reaches 40, the target score of the series, and the other stays from 0 to 39"
```

## Read the results

The standings are public, computed from the matches on every read:

```bash
curl -s "$BASE/tournaments/open-de-printemps-2027/series/1re-serie-a/standings" \
  | jq -c '.pools[0].standings[] | {rank, team: .team.number, points, goal_average}'
```

```json
{"rank":1,"team":101,"points":3,"goal_average":8}
{"rank":2,"team":104,"points":1,"goal_average":-8}
{"rank":3,"team":102,"points":0,"goal_average":0}
{"rank":3,"team":103,"points":0,"goal_average":0}
```

Teams 102 and 103 are level, so they share rank 3. The calendar of the weekend, ISO week 2027-W14, shows the match on
its slot, and the free slots:

```bash
curl -s "$BASE/tournaments/open-de-printemps-2027/calendar?week=2027-W14" \
  | jq -c '.weeks[0].slots[] | {court: .court.number, date, time, match: .match.number}'
```

```json
{"court":1,"date":"2027-04-10","time":"10:00","match":1}
{"court":2,"date":"2027-04-10","time":"10:00","match":null}
{"court":1,"date":"2027-04-10","time":"14:00","match":null}
{"court":1,"date":"2027-04-11","time":"10:00","match":null}
{"court":2,"date":"2027-04-11","time":"10:00","match":null}
{"court":1,"date":"2027-04-11","time":"14:00","match":null}
```

## What you learned

You ran a tournament from its draft to its first standings: the organizer token, the draft that stays private, the
series and its number block, the two views of a team, the draw and its round robin, the slots of the courts, and a
result checked against the target score.

Next:

- [Get the OpenAPI contract](../how-to/get-the-openapi-contract.md) to explore every route in an API client.
- [Tournament lifecycle](../explanation/tournament-lifecycle.md) to see what can change at each status.
