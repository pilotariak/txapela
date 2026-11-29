// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

// The slot of a match (src/api/matches.rs): a match placed on a slot, moved to another one, or
// removed from its slot while the tournament is in pools, against a migrated D1 in Miniflare.
// Players and clubs are fictional.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import {
  ORGANIZER_TOKEN,
  assertProblem,
  createSeries,
  createTeams,
  createTournament,
  defineSlots,
  drawnTournament,
  moveTo,
  placeMatch,
  recordResult,
  seriesPath,
  startApi,
} from "./worker.mjs";

let mf;
let db;
let call;

before(async () => {
  ({ mf, db, call } = await startApi());
});

after(async () => {
  await mf.dispose();
});

const asOrganizer = { token: ORGANIZER_TOKEN };

let lastSlug = 0;

// A tournament in pools with 8 teams in two pools of 4 (A holds 101, 104, 105 and 108; its
// match 1 is 101 against 108) and the slots of the fixture weekend. `options` go to
// drawnTournament.
async function drawn(options = {}) {
  lastSlug += 1;
  const slug = `placement-${lastSlug}`;
  await drawnTournament(call, slug, options);
  await defineSlots(call, slug);
  return slug;
}

const SATURDAY_10 = { court: 1, date: "2027-04-10", time: "10:00" };
const SATURDAY_10_B = { court: 2, date: "2027-04-10", time: "10:00" };
const SUNDAY_14 = { court: 1, date: "2027-04-11", time: "14:00" };

// The slot of a match as the API shows it.
function shown({ court, date, time }) {
  return { court: { number: court, name: court === 1 ? "Trinquet A" : "Trinquet B" }, date, time };
}

// The matches that hold a slot, as D1 holds them: "pool+number court date time".
async function placed(slug) {
  const { results } = await db
    .prepare(
      `SELECT p.number AS pool, x.number AS number, c.position AS court, sl.date AS date, sl.time AS time
       FROM matches x JOIN pools p ON p.id = x.pool_id JOIN series s ON s.id = x.series_id
       JOIN tournaments t ON t.id = s.tournament_id JOIN slots sl ON sl.id = x.slot_id
       JOIN courts c ON c.id = sl.court_id WHERE t.slug = ? ORDER BY p.number, x.number`,
    )
    .bind(slug)
    .all();
  return results.map(({ pool, number, court, date, time }) => `${"ABCDEFGH"[pool - 1]}${number} ${court} ${date} ${time}`);
}

async function matchOf(slug, pool, number) {
  return (await call("GET", seriesPath(slug, `/pools/${pool}/matches/${number}`))).json();
}

async function assertInvalid(res, detail) {
  const body = await assertProblem(res, 422, "invalid-request");
  assert.match(body.detail ?? "", detail, `the detail names the rule: ${body.detail}`);
  return body;
}

async function moveToFinals(slug) {
  const res = await call("PATCH", `/tournaments/${slug}`, { ...asOrganizer, body: { status: "finals" } });
  assert.equal(res.status, 200, `${slug} moved to finals`);
  await res.body?.cancel();
}

describe("PUT /tournaments/:slug/series/:series/pools/:pool/matches/:match/slot", () => {
  test("places a match on a free slot: the match shows its slot, the others none", async () => {
    const slug = await drawn();
    const res = await placeMatch(call, slug, "A", 1, SATURDAY_10);
    assert.equal(res.status, 200);
    const match = await res.json();
    assert.deepEqual(
      [match.pool, match.number, match.state, match.slot],
      ["A", 1, "scheduled", shown(SATURDAY_10)],
      "the match on Trinquet A, Saturday 10:00",
    );
    assert.deepEqual(await matchOf(slug, "A", 1), match, "stored");
    const { matches } = await (await call("GET", seriesPath(slug, "/matches"))).json();
    assert.deepEqual(
      matches.filter((game) => game.slot !== undefined).map((game) => `${game.pool}${game.number}`),
      ["A1"],
      "the other matches have no slot yet: their date is to set",
    );
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"]);
  });

  test("moves a match to another free slot, and frees the first one", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const res = await placeMatch(call, slug, "A", 1, SUNDAY_14);
    assert.equal(res.status, 200);
    assert.deepEqual((await res.json()).slot, shown(SUNDAY_14));
    const other = await placeMatch(call, slug, "A", 2, SATURDAY_10);
    assert.equal(other.status, 200, "the first slot is free again");
    await other.body?.cancel();
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-11 14:00", "A2 1 2027-04-10 10:00"]);
  });

  test("a match placed again on its own slot stays there", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const res = await placeMatch(call, slug, "A", 1, SATURDAY_10);
    assert.equal(res.status, 200);
    assert.deepEqual((await res.json()).slot, shown(SATURDAY_10));
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"]);
  });

  test("a slot that holds another match answers 409 slot-taken", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const problem = await assertProblem(await placeMatch(call, slug, "B", 1, SATURDAY_10), 409, "slot-taken");
    assert.equal(problem.detail, "slot: holds match 1 of pool A of series 1re-serie-a", "the detail names the match");
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"], "nothing changed");
  });

  test("a team may play two matches at the same date and time on two courts", async () => {
    const slug = await drawn();
    const { matches } = await (await call("GET", seriesPath(slug, "/matches"))).json();
    const second = matches.find(
      (game) => game.pool === "A" && game.number !== 1 && game.teams.some((team) => team.number === 101),
    );
    assert.ok(second !== undefined, "team 101 plays another match of pool A");
    for (const [number, slot] of [
      [1, SATURDAY_10],
      [second.number, SATURDAY_10_B],
    ]) {
      const res = await placeMatch(call, slug, "A", number, slot);
      assert.equal(res.status, 200, `match A${number} placed: no conflict rule yet (#21)`);
      await res.body?.cancel();
    }
  });

  test("a result keeps the slot of the match", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const res = await recordResult(call, slug, "A", 1, { teams: [101, 108], score: [40, 30] });
    assert.equal(res.status, 200);
    const played = await res.json();
    assert.deepEqual([played.state, played.slot], ["played", shown(SATURDAY_10)], "played where it was placed");
    const moved = await placeMatch(call, slug, "A", 1, SUNDAY_14);
    assert.equal(moved.status, 200, "a played match can move, to correct where it was played");
    assert.deepEqual((await moved.json()).state, "played");
  });

  const invalid = [
    ["a slot the tournament does not have", { ...SATURDAY_10, time: "11:00" }, /^court, date, time: the tournament has no such slot: define it first$/],
    ["a court the tournament does not have", { ...SATURDAY_10, court: 3 }, /^court, date, time: the tournament has no such slot/],
    ["a date that is not YYYY-MM-DD", { ...SATURDAY_10, date: "10/04/2027" }, /^date: is a date YYYY-MM-DD$/],
    ["a time that is not HH:MM", { ...SATURDAY_10, time: "10h00" }, /^time: is a time HH:MM from 00:00 to 23:59$/],
    ["no court", { date: "2027-04-10", time: "10:00" }, /missing field `court`/],
    ["an unknown field", { ...SATURDAY_10, slot: 1 }, /unknown field `slot`/],
    ["a null", { ...SATURDAY_10, time: null }, /^time cannot be null$/],
  ];
  for (const [what, body, detail] of invalid) {
    test(`${what} answers 422 invalid-request`, async () => {
      const slug = await drawn();
      await assertInvalid(await placeMatch(call, slug, "A", 1, body), detail);
      assert.deepEqual(await placed(slug), [], "nothing written");
    });
  }

  test("matches are placed while the tournament is pools only", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    await moveToFinals(slug);
    const problem = await assertProblem(await placeMatch(call, slug, "A", 2, SUNDAY_14), 409, "not-in-pools");
    assert.equal(problem.detail, "status: pools are drawn and played while the tournament is pools, not finals");
    await assertProblem(await placeMatch(call, slug, "A", 1, SUNDAY_14), 409, "not-in-pools");
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"], "the slots stay");
  });

  test("checks 401, then 404, then the body, then the status, then the slot, then its match", async () => {
    const slug = await drawn();
    const path = seriesPath(slug, "/pools/A/matches/2/slot");
    await assertProblem(await call("PUT", path, { body: "{" }), 401, "unauthorized");
    await assertProblem(await call("PUT", path, { token: "wrong-token", body: SATURDAY_10 }), 401, "unauthorized");
    await assertProblem(await placeMatch(call, slug, "A", 9, "{"), 404, "not-found");
    await assertProblem(await placeMatch(call, slug, "Q", 1, "{"), 404, "not-found");
    await assertProblem(await placeMatch(call, "no-such-tournament", "A", 1, "{"), 404, "not-found");
    await assertInvalid(await placeMatch(call, slug, "A", 2, { court: 1 }), /missing field `date`/);
    await assertInvalid(await placeMatch(call, slug, "A", 2, { ...SATURDAY_10, time: "11:00" }), /no such slot/);
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    await assertProblem(await placeMatch(call, slug, "A", 2, SATURDAY_10), 409, "slot-taken");
    await moveToFinals(slug);
    await assertInvalid(await placeMatch(call, slug, "A", 2, { court: 1 }), /missing field `date`/);
    await assertProblem(await placeMatch(call, slug, "A", 2, { ...SATURDAY_10, time: "11:00" }), 409, "not-in-pools");
  });

  test("GET, POST and PATCH on the slot of a match answer 405", async () => {
    const slug = await drawn();
    for (const method of ["GET", "POST", "PATCH"]) {
      await assertProblem(await call(method, seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer), 405, "method-not-allowed");
    }
  });
});

describe("DELETE /tournaments/:slug/series/:series/pools/:pool/matches/:match/slot", () => {
  test("removes a match from its slot: it stays scheduled, its date to set, and the slot is free", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const res = await call("DELETE", seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer);
    assert.equal(res.status, 200);
    const match = await res.json();
    assert.deepEqual([match.state, match.slot], ["scheduled", undefined], "no slot, not postponed (#22)");
    assert.deepEqual(await matchOf(slug, "A", 1), match, "stored");
    assert.deepEqual(await placed(slug), []);
    const again = await call("DELETE", seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer);
    assert.equal(again.status, 200, "a match without a slot stays without one");
    await again.body?.cancel();
  });

  test("checks 401, then 404, then the status", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const path = seriesPath(slug, "/pools/A/matches/1/slot");
    await assertProblem(await call("DELETE", path), 401, "unauthorized");
    await assertProblem(await call("DELETE", seriesPath(slug, "/pools/A/matches/9/slot"), asOrganizer), 404, "not-found");
    await moveToFinals(slug);
    await assertProblem(await call("DELETE", path, asOrganizer), 409, "not-in-pools");
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"], "the match keeps its slot");
  });
});

describe("a new draw or a move", () => {
  test("a new draw generates matches without a slot, and frees the slots", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    await (await placeMatch(call, slug, "B", 1, SUNDAY_14)).body?.cancel();
    const res = await call("POST", seriesPath(slug, "/draw"), { ...asOrganizer, body: { pool_size: 4, seeds: [108] } });
    assert.equal(res.status, 201, "drawn again");
    await res.body?.cancel();
    assert.deepEqual(await placed(slug), [], "the new matches wait for a slot");
    const again = await placeMatch(call, slug, "A", 1, SATURDAY_10);
    assert.equal(again.status, 200, "the slot is free for the new matches");
    await again.body?.cancel();
  });

  test("a move generates the matches of its two pools without a slot, and leaves the other pools placed", async () => {
    const slug = await drawn({ teams: 12 });
    for (const [pool, slot] of [
      ["A", SATURDAY_10],
      ["B", SATURDAY_10_B],
      ["C", SUNDAY_14],
    ]) {
      await (await placeMatch(call, slug, pool, 1, slot)).body?.cancel();
    }
    const { pools } = await (await call("GET", seriesPath(slug, "/pools"))).json();
    const team = pools[0].teams[3].number;
    const res = await call("POST", seriesPath(slug, "/pools/B/teams"), { ...asOrganizer, body: { number: team } });
    assert.equal(res.status, 200, `team ${team} moves from A to B`);
    await res.body?.cancel();
    assert.deepEqual(await placed(slug), ["C1 1 2027-04-11 14:00"], "pool C keeps its slot; A and B wait for theirs");
  });
});

// Placements at once: D1 checks that the slot is free, and that the pools are still at the
// revision the route read, in the statement that places the match.
describe("concurrent placements", () => {
  test("two matches on one slot: one is placed, the other answers 409 slot-taken", async () => {
    for (let round = 0; round < 6; round += 1) {
      const slug = await drawn();
      const responses = await Promise.all([
        placeMatch(call, slug, "A", 1, SATURDAY_10),
        placeMatch(call, slug, "B", 1, SATURDAY_10),
      ]);
      const statuses = responses.map((res) => res.status).sort();
      assert.deepEqual(statuses, [200, 409], `round ${round}: one placement only`);
      const winner = responses.find((res) => res.status === 200);
      const loser = responses.find((res) => res.status === 409);
      const match = await winner.json();
      await assertProblem(loser, 409, "slot-taken");
      assert.deepEqual(await placed(slug), [`${match.pool}1 1 2027-04-10 10:00`], `round ${round}: one match on the slot`);
    }
  });

  test("a placement and a move: a placement answered 200 is the one stored, or a move came after it", async () => {
    for (let round = 0; round < 6; round += 1) {
      const slug = await drawn();
      const place = () => placeMatch(call, slug, "A", 1, SATURDAY_10);
      const move = () => call("POST", seriesPath(slug, "/pools/A/teams"), { ...asOrganizer, body: { number: 102 } });
      const responses = await Promise.all(round % 2 === 0 ? [place(), move()] : [move(), place()]);
      const [placement, moved] = round % 2 === 0 ? responses : [responses[1], responses[0]];
      assert.equal(moved.status, 200, `round ${round}: team 102 moves to pool A`);
      await moved.body?.cancel();
      assert.equal(placement.status, 200, `round ${round}: match A1 exists before and after the move`);
      const match = await placement.json();
      const stored = await placed(slug);
      if (stored.length === 0) {
        // The move came after the placement and generated the matches again.
        continue;
      }
      assert.deepEqual(stored, ["A1 1 2027-04-10 10:00"], `round ${round}: one match on the slot`);
      assert.deepEqual(
        (await matchOf(slug, "A", 1)).teams,
        match.teams,
        `round ${round}: the match on the slot is the one the placement answered`,
      );
    }
  });
});

describe("the slot of a match and the calendar", () => {
  test("a freed slot can be given to another match, and the calendar follows", async () => {
    const slug = await drawn();
    await (await placeMatch(call, slug, "A", 1, SATURDAY_10)).body?.cancel();
    const removed = await call("DELETE", seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer);
    assert.equal(removed.status, 200, "match A1 leaves the slot");
    await removed.body?.cancel();
    const other = await placeMatch(call, slug, "B", 1, SATURDAY_10);
    assert.equal(other.status, 200, "match B1 takes the free slot");
    await other.body?.cancel();
    assert.deepEqual(await placed(slug), ["B1 1 2027-04-10 10:00"], "one holder in D1");
    const { weeks } = await (await call("GET", `/tournaments/${slug}/calendar`)).json();
    const held = weeks[0].slots.filter((slot) => slot.match !== undefined);
    assert.deepEqual(held.map((slot) => `${slot.match.pool}${slot.match.number}`), ["B1"], "the calendar shows the new holder");
    assert.deepEqual(
      held[0].match.teams.map((team) => team.number),
      (await matchOf(slug, "B", 1)).teams.map((team) => team.number),
      "with the teams of the match in D1",
    );
  });

  test("a placement body with a wrong type for court, date or time is 422", async () => {
    const slug = await drawn();
    for (const body of [
      { ...SATURDAY_10, court: "1" },
      { ...SATURDAY_10, court: 1.5 },
      { ...SATURDAY_10, date: 20270410 },
      { ...SATURDAY_10, time: 1000 },
      { court: 1, date: "2027-04-10" },
    ]) {
      await assertProblem(await placeMatch(call, slug, "A", 1, body), 422, "invalid-request");
    }
    assert.deepEqual(await placed(slug), [], "nothing written");
  });

  test("a slot held by a match of one series refuses match 1 of another series", async () => {
    lastSlug += 1;
    const slug = `placement-${lastSlug}`;
    await createTournament(call, {
      slug,
      specialties: [
        { specialty: "paleta_gomme_creuse", target_score: 40 },
        { specialty: "paleta_gomme_pleine", target_score: 30 },
      ],
    });
    await createSeries(call, slug, { max_teams: 16 });
    await createTeams(call, slug, { count: 4 });
    await createSeries(call, slug, {
      slug: "2e-serie-b",
      name: "2e Série B",
      specialty: "paleta_gomme_pleine",
      number_block: 200,
      max_teams: 16,
    });
    await createTeams(call, slug, { count: 4, first: 201, series: "2e-serie-b" });
    await moveTo(call, slug, "pools");
    for (const series of ["1re-serie-a", "2e-serie-b"]) {
      const draw = await call("POST", `/tournaments/${slug}/series/${series}/draw`, {
        ...asOrganizer,
        body: { pool_size: 4 },
      });
      assert.equal(draw.status, 201, `${series} drawn`);
      await draw.body?.cancel();
    }
    await defineSlots(call, slug);
    const first = await call("PUT", `/tournaments/${slug}/series/1re-serie-a/pools/A/matches/1/slot`, {
      ...asOrganizer,
      body: SATURDAY_10,
    });
    assert.equal(first.status, 200, "match 1 of the first series placed");
    await first.body?.cancel();
    const problem = await assertProblem(
      await call("PUT", `/tournaments/${slug}/series/2e-serie-b/pools/A/matches/1/slot`, {
        ...asOrganizer,
        body: SATURDAY_10,
      }),
      409,
      "slot-taken",
    );
    assert.equal(problem.detail, "slot: holds match 1 of pool A of series 1re-serie-a", "the detail names the series of the holder");
    assert.deepEqual(await placed(slug), ["A1 1 2027-04-10 10:00"], "nothing changed");
  });
});

// A placement at once with a new draw: D1 refuses the write at the revision the placement read,
// and the route reads the new pools again before it writes. Whatever request wins, a slot holds
// one match at most, and every other match of the new draw waits for its own slot.
describe("a placement concurrent with a new draw", () => {
  test("no regenerated match is left with a stale slot", async () => {
    for (let round = 0; round < 6; round += 1) {
      const slug = await drawn();
      const responses = await Promise.all([
        placeMatch(call, slug, "A", 1, SATURDAY_10),
        call("POST", seriesPath(slug, "/draw"), { ...asOrganizer, body: { pool_size: 4, seeds: [108] } }),
      ]);
      const [placement, redrawn] = responses;
      assert.equal(redrawn.status, 201, `round ${round}: drawn again`);
      await redrawn.body?.cancel();
      assert.equal(placement.status, 200, `round ${round}: the placement answered`);
      const match = await placement.json();
      const stored = await placed(slug);
      assert.ok(stored.length <= 1, `round ${round}: one match at most on the slot`);
      if (stored.length === 1) {
        assert.deepEqual(stored, ["A1 1 2027-04-10 10:00"], `round ${round}: A1 on the slot`);
        assert.deepEqual(
          (await matchOf(slug, "A", 1)).teams,
          match.teams,
          `round ${round}: the match on the slot is the one the placement answered`,
        );
      }
      const { matches } = await (await call("GET", seriesPath(slug, "/matches"))).json();
      assert.deepEqual(
        matches.filter((game) => game.slot !== undefined).map((game) => `${game.pool}${game.number}`),
        stored.length === 1 ? ["A1"] : [],
        `round ${round}: no other match of the new draw holds a slot`,
      );
    }
  });
});
