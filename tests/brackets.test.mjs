// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

// The brackets API (src/api/brackets.rs): the bracket templates of txapela, and the bracket of a
// series, set from a template or of the organizer's own, checked against its pools, and removed by
// a new draw or a move, against a migrated D1 in Miniflare. Players and clubs are fictional.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import {
  ORGANIZER_TOKEN,
  assertProblem,
  createSeries,
  createTeams,
  createTournament,
  drawnTournament,
  moveTo,
  recordResult,
  seriesPath,
  setBracket,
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

const rank = (pool, at) => ({ pool, rank: at });
const won = (key) => ({ winner_of: key });

// The two templates of txapela, as the issue describes them.
const TWO_POOLS_OF_FOUR = [
  { key: "QF1", phase: "quarter_final", sides: [rank("A", 1), rank("B", 4)] },
  { key: "QF2", phase: "quarter_final", sides: [rank("B", 2), rank("A", 3)] },
  { key: "QF3", phase: "quarter_final", sides: [rank("B", 1), rank("A", 4)] },
  { key: "QF4", phase: "quarter_final", sides: [rank("A", 2), rank("B", 3)] },
  { key: "SF1", phase: "semi_final", sides: [won("QF1"), won("QF2")] },
  { key: "SF2", phase: "semi_final", sides: [won("QF3"), won("QF4")] },
  { key: "F", phase: "final", sides: [won("SF1"), won("SF2")] },
];
const ONE_POOL_OF_SIX = [
  { key: "B1", phase: "barrage", sides: [rank("A", 3), rank("A", 6)] },
  { key: "B2", phase: "barrage", sides: [rank("A", 4), rank("A", 5)] },
  { key: "SF1", phase: "semi_final", sides: [rank("A", 1), won("B2")] },
  { key: "SF2", phase: "semi_final", sides: [rank("A", 2), won("B1")] },
  { key: "F", phase: "final", sides: [won("SF1"), won("SF2")] },
];

// Semi-finals of the organizer's own for two pools: the first two of each pool.
function crossedSemis() {
  return [
    { key: "SF1", phase: "semi_final", sides: [rank("A", 1), rank("B", 2)] },
    { key: "SF2", phase: "semi_final", sides: [rank("B", 1), rank("A", 2)] },
    { key: "F", phase: "final", sides: [won("SF1"), won("SF2")] },
  ];
}

// Semi-finals of the organizer's own for one pool of four.
function ownSemis() {
  return [
    { key: "SF1", phase: "semi_final", sides: [rank("A", 1), rank("A", 4)] },
    { key: "SF2", phase: "semi_final", sides: [rank("A", 2), rank("A", 3)] },
    { key: "F", phase: "final", sides: [won("SF1"), won("SF2")] },
  ];
}

let lastSlug = 0;

// A tournament in pools with the series 1re-serie-a drawn: by default 8 teams in two pools of 4,
// A holding 101, 104, 105 and 108, B holding 102, 103, 106 and 107.
async function drawn(options) {
  lastSlug += 1;
  const slug = `brackets-${lastSlug}`;
  await drawnTournament(call, slug, options);
  return slug;
}

async function bracketOf(slug, options = {}) {
  const res = await call("GET", seriesPath(slug, "/bracket"), options);
  assert.equal(res.status, 200, `GET the bracket of ${slug}`);
  return res.json();
}

// The bracket as D1 stores it: the JSON text of series.bracket, or null.
async function stored(slug) {
  return storedSeries(slug, "1re-serie-a");
}

// The bracket as D1 stores it for another series of the same tournament.
async function storedSeries(slug, series) {
  const row = await db
    .prepare(
      `SELECT s.bracket AS bracket FROM series s JOIN tournaments t ON t.id = s.tournament_id
       WHERE t.slug = ? AND s.slug = ?`,
    )
    .bind(slug, series)
    .first();
  return row.bracket;
}

async function set(slug, body) {
  const res = await setBracket(call, slug, body);
  assert.equal(res.status, 200, `bracket set on ${slug}`);
  return res.json();
}

async function assertInvalid(res, detail) {
  const body = await assertProblem(res, 422, "invalid-request");
  assert.match(body.detail ?? "", detail, `the detail names the rule: ${body.detail}`);
  return body;
}

// Moves a tournament in pools on to finals.
async function toFinals(slug) {
  const res = await call("PATCH", `/tournaments/${slug}`, { ...asOrganizer, body: { status: "finals" } });
  assert.equal(res.status, 200, `${slug} moved to finals`);
  await res.body?.cancel();
}

function moveTeam(slug, pool, number) {
  return call("POST", seriesPath(slug, `/pools/${pool}/teams`), { ...asOrganizer, body: { number } });
}

describe("GET /bracket-templates", () => {
  test("lists the templates by name, with the pools each one fits, and needs no token", async () => {
    const res = await call("GET", "/bracket-templates");
    assert.equal(res.status, 200);
    assert.equal(res.headers.get("cache-control"), "private, no-store", "an API response");
    assert.deepEqual(await res.json(), {
      templates: [
        { name: "one-pool-of-six", pools: [{ pool: "A", min_teams: 6 }], matches: ONE_POOL_OF_SIX },
        {
          name: "two-pools-of-four",
          pools: [
            { pool: "A", min_teams: 4 },
            { pool: "B", min_teams: 4 },
          ],
          matches: TWO_POOLS_OF_FOUR,
        },
      ],
    });
    const withToken = await call("GET", "/bracket-templates", { token: "not-the-organizer-token" });
    assert.equal(withToken.status, 200, "the route reads no token, like the health route");
    await withToken.body?.cancel();
  });
});

describe("GET /tournaments/:slug/series/:series/bracket", () => {
  test("is empty until the organizer sets one, and hidden with its draft", async () => {
    lastSlug += 1;
    const slug = `brackets-${lastSlug}`;
    await createTournament(call, { slug });
    await createSeries(call, slug);
    assert.deepEqual(await bracketOf(slug, asOrganizer), { matches: [] }, "no bracket");
    await assertProblem(await call("GET", seriesPath(slug, "/bracket")), 404, "not-found");
    const drawnSlug = await drawn();
    assert.deepEqual(await bracketOf(drawnSlug), { matches: [] }, "drawn, still without a bracket");
    await assertProblem(await call("GET", `/tournaments/${drawnSlug}/series/no-such-series/bracket`), 404, "not-found");
    await assertProblem(await call("GET", `/tournaments/no-such-tournament/series/1re-serie-a/bracket`), 404, "not-found");
  });
});

describe("PUT /tournaments/:slug/series/:series/bracket", () => {
  test("copies a template, which the series keeps with its name", async () => {
    const slug = await drawn();
    const body = await set(slug, { template: "two-pools-of-four" });
    assert.deepEqual(body, { template: "two-pools-of-four", matches: TWO_POOLS_OF_FOUR }, "the template's matches");
    assert.deepEqual(await bracketOf(slug), body, "public, like the pools");
    assert.deepEqual(
      JSON.parse(await stored(slug)),
      { template: "two-pools-of-four", matches: TWO_POOLS_OF_FOUR },
      "the series stores its own copy, not a reference",
    );
    assert.doesNotMatch(JSON.stringify(body), /first_name|number|licence|contact/, "pool ranks and keys only");
  });

  test("sets a bracket of the organizer's own, which replaces the one the series has", async () => {
    const slug = await drawn();
    await set(slug, { template: "two-pools-of-four" });
    const body = await set(slug, { matches: crossedSemis() });
    assert.deepEqual(body, { matches: crossedSemis() }, "no template");
    assert.deepEqual(await bracketOf(slug, asOrganizer), body, "replaced");
  });

  test("copies one pool of six with its barrages", async () => {
    const slug = await drawn({ teams: 6, draw: { pools: 1 } });
    const body = await set(slug, { template: "one-pool-of-six" });
    assert.deepEqual(body, { template: "one-pool-of-six", matches: ONE_POOL_OF_SIX });
  });

  test("two-pools-of-four also fits two pools of five", async () => {
    const slug = await drawn({ teams: 10, draw: { pools: 2 } });
    const body = await set(slug, { template: "two-pools-of-four" });
    assert.deepEqual(
      body,
      { template: "two-pools-of-four", matches: TWO_POOLS_OF_FOUR },
      "ranks 1 to 4 exist in each pool of five",
    );
    assert.deepEqual(JSON.parse(await stored(slug)), body, "stored");
  });

  test("a bracket belongs to one series, not to its tournament", async () => {
    lastSlug += 1;
    const slug = `brackets-${lastSlug}`;
    await createTournament(call, { slug });
    await createSeries(call, slug);
    await createSeries(call, slug, {
      slug: "2e-serie-b",
      name: "2e Série B",
      position: 2,
      number_block: 200,
    });
    await createTeams(call, slug, { count: 4 });
    await createTeams(call, slug, { count: 4, first: 201, series: "2e-serie-b" });
    await moveTo(call, slug, "pools");
    for (const series of ["1re-serie-a", "2e-serie-b"]) {
      const draw = await call("POST", `/tournaments/${slug}/series/${series}/draw`, {
        ...asOrganizer,
        body: { pools: 1 },
      });
      assert.equal(draw.status, 201, `${series} drawn`);
      await draw.body?.cancel();
    }

    const first = ownSemis();
    assert.deepEqual(await set(slug, { matches: first }), { matches: first }, "first series");
    assert.deepEqual(
      await call("GET", `/tournaments/${slug}/series/2e-serie-b/bracket`).then((res) => res.json()),
      { matches: [] },
      "the other series has no bracket",
    );
    assert.equal(await storedSeries(slug, "2e-serie-b"), null, "nothing written for the other series");

    const other = [
      { key: "X1", phase: "semi_final", sides: [rank("A", 1), rank("A", 2)] },
      { key: "X2", phase: "semi_final", sides: [rank("A", 3), rank("A", 4)] },
      { key: "Z", phase: "final", sides: [won("X1"), won("X2")] },
    ];
    const res = await call("PUT", `/tournaments/${slug}/series/2e-serie-b/bracket`, {
      ...asOrganizer,
      body: { matches: other },
    });
    assert.equal(res.status, 200, "the other series sets its own bracket");
    await res.body?.cancel();
    assert.deepEqual(JSON.parse(await storedSeries(slug, "1re-serie-a")), { matches: first }, "first kept");
    assert.deepEqual(JSON.parse(await storedSeries(slug, "2e-serie-b")), { matches: other }, "second distinct");
  });

  test("refuses a template that does not fit the pools of the series", async () => {
    const six = await drawn({ teams: 6, draw: { pools: 1 } });
    await assertInvalid(await setBracket(call, six, { template: "two-pools-of-four" }), /^matches\[0\]\.sides\[1\]\.pool: names no pool of the series$/);
    const eight = await drawn();
    await assertInvalid(await setBracket(call, eight, { template: "one-pool-of-six" }), /^matches\[0\]\.sides\[1\]\.rank: is beyond the teams of its pool$/);
    assert.equal(await stored(eight), null, "nothing written");
  });

  test("takes exactly one of template and matches, without an unknown field or a null", async () => {
    const slug = await drawn();
    for (const body of [{ template: "two-pools-of-four", matches: crossedSemis() }, {}]) {
      await assertInvalid(await setBracket(call, slug, body), /^template, matches: give exactly one of them$/);
    }
    await assertInvalid(await setBracket(call, slug, { template: "two-pools-of-four", teams: [] }), /unknown field `teams`/);
    await assertInvalid(await setBracket(call, slug, { template: null }), /^template cannot be null$/);
    await assertInvalid(await setBracket(call, slug, { matches: [{ ...crossedSemis()[0], sides: [rank("A", 1), { winner_of: null }] }] }), /^matches\[0\]\.sides\[1\]\.winner_of cannot be null$/);
    await assertInvalid(await setBracket(call, slug, "{"), /^the body is not JSON$/);
  });

  test("names the place of a broken rule by its index, never by the value sent", async () => {
    const slug = await drawn();
    const changed = (change) => {
      const matches = crossedSemis();
      change(matches);
      return { matches };
    };
    const cases = [
      [{ template: "four-pools-of-eight" }, /^template: names no bracket template of txapela$/, "four-pools-of-eight"],
      [{ template: "Two Pools" }, /^template: 3 to 64 characters among a-z, 0-9 and single hyphens/, "Two Pools"],
      [changed((m) => (m[0].key = "sf-one")), /^matches\[0\]\.key: 1 to 8 characters, an uppercase letter then uppercase letters or digits$/, "sf-one"],
      [changed((m) => (m[1].key = "SF1")), /^matches\[1\]\.key: another match of the bracket has this key$/],
      [changed((m) => (m[0].phase = "pool")), /^matches\[0\]\.phase: is barrage, quarter_final, semi_final or final: a bracket holds no pool match$/],
      [changed((m) => (m[0].phase = "third_place")), /^matches\[0\]\.phase: /, "third_place"],
      [changed((m) => m[0].sides.pop()), /^matches\[0\]\.sides: holds the two sides of the match$/],
      [changed((m) => (m[0].sides[1] = { pool: "B", rank: 2, winner_of: "F" })), /^matches\[0\]\.sides\[1\]: give pool and rank, or winner_of$/],
      [changed((m) => (m[0].sides[1] = rank("Q", 2))), /^matches\[0\]\.sides\[1\]\.pool: names no pool of the series$/],
      [changed((m) => (m[0].sides[1] = rank("b", 2))), /^matches\[0\]\.sides\[1\]\.pool: is one uppercase letter, A to Z$/],
      [changed((m) => (m[0].sides[1] = rank("B", 5))), /^matches\[0\]\.sides\[1\]\.rank: is beyond the teams of its pool$/],
      [changed((m) => (m[0].sides[1] = rank("B", 0))), /^matches\[0\]\.sides\[1\]\.rank: is an integer from 1$/],
      [changed((m) => (m[1].sides[1] = rank("A", 1))), /^matches\[1\]\.sides\[1\]: takes a pool rank that another side takes already$/],
      [
        changed((m) => {
          m[0].sides[1] = rank("A", 3);
          m[1].sides[0] = rank("A", 4);
        }),
        /^matches: no side takes a team of pool B: every pool of the series sends at least one team to the bracket$/,
      ],
      [changed((m) => (m[2].sides[1] = won("SF9"))), /^matches\[2\]\.sides\[1\]\.winner_of: names no match of the bracket$/, "SF9"],
      [changed((m) => (m[1].phase = "final")), /^matches: holds exactly one match whose phase is final, not 2$/],
      [
        changed((m) => {
          m[0].phase = "quarter_final";
          m[0].sides[1] = won("SF2");
          m[2].sides[1] = rank("B", 2);
        }),
        /^matches\[0\]\.sides\[1\]\.winner_of: names a match of the same or a later phase/,
      ],
      [changed((m) => (m[2].sides[1] = won("SF1"))), /^matches\[2\]\.sides\[1\]\.winner_of: names a match whose winner another side takes already$/],
      [changed((m) => (m[2].sides[1] = rank("B", 3))), /^matches\[1\]: sends its winner to no match/],
      [
        changed((m) =>
          m.push(
            { key: "B1", phase: "barrage", sides: [rank("A", 3), won("B2")] },
            { key: "B2", phase: "barrage", sides: [rank("B", 3), won("B1")] },
          ),
        ),
        /^matches\[3\]: its winner never reaches the final: these matches take each other's winners$/,
      ],
    ];
    for (const [body, detail, sent] of cases) {
      const problem = await assertInvalid(await setBracket(call, slug, body), detail);
      if (sent !== undefined) {
        assert.ok(!problem.detail.includes(sent), `${problem.detail}: the value sent is not quoted`);
      }
    }
    assert.equal(await stored(slug), null, "no refused bracket is written");
  });

  test("refuses a winner of itself, a bracket with no final and a winner of the final", async () => {
    const slug = await drawn();
    const changed = (change) => {
      const matches = crossedSemis();
      change(matches);
      return { matches };
    };
    const cases = [
      [
        changed((m) => {
          m[0].sides[1] = won("SF1");
          m[1].sides[1] = rank("B", 2);
          m[2].sides[1] = rank("A", 2);
        }),
        /^matches\[0\]\.sides\[1\]\.winner_of: names its own match$/,
        "SF1",
      ],
      [
        changed((m) => (m[2].phase = "semi_final")),
        /^matches: holds exactly one match whose phase is final, not 0$/,
      ],
      [
        changed((m) => {
          m[0].sides[1] = won("F");
          m[2].sides[1] = rank("B", 2);
        }),
        /^matches\[0\]\.sides\[1\]\.winner_of: names the final, whose winner wins the series$/,
        "F",
      ],
    ];
    for (const [body, detail, sent] of cases) {
      const problem = await assertInvalid(await setBracket(call, slug, body), detail);
      if (sent !== undefined) {
        assert.ok(!problem.detail.includes(sent), `${problem.detail}: no value of the body is quoted`);
      }
    }
    assert.equal(await stored(slug), null, "no refused bracket is written");
  });

  test("refuses a bracket of more than 255 matches", async () => {
    const slug = await drawn();
    // The cap is checked before the form of each match: small entries keep the body under the
    // 16 KiB limit, so the detail names the cap rather than the size of the body.
    const matches = Array.from({ length: 256 }, () => ({ key: "A", phase: "f", sides: [{}, {}] }));
    await assertInvalid(await setBracket(call, slug, { matches }), /^matches: holds at most 255 matches$/);
    assert.equal(await stored(slug), null, "nothing written");
  });

  test("refuses null for the matches, a key, a phase or the sides of a match", async () => {
    const slug = await drawn();
    const [first] = ownSemis();
    for (const [body, detail] of [
      [{ matches: null }, /^matches cannot be null$/],
      [{ matches: [{ ...first, key: null }] }, /^matches\[0\]\.key cannot be null$/],
      [{ matches: [{ ...first, phase: null }] }, /^matches\[0\]\.phase cannot be null$/],
      [{ matches: [{ ...first, sides: null }] }, /^matches\[0\]\.sides cannot be null$/],
    ]) {
      await assertInvalid(await setBracket(call, slug, body), detail);
    }
    assert.equal(await stored(slug), null, "nothing written");
  });

  test("a series not drawn yet has no pools to check a bracket against", async () => {
    lastSlug += 1;
    const slug = `brackets-${lastSlug}`;
    await createTournament(call, { slug });
    await createSeries(call, slug, { max_teams: 16 });
    await createTeams(call, slug, { count: 8 });
    await moveTo(call, slug, "pools");
    await assertInvalid(
      await setBracket(call, slug, { template: "two-pools-of-four" }),
      /^matches: the series has no pools yet: a bracket is set once the series is drawn$/,
    );
  });

  test("checks 401, then 404, then the body, then the status, then the bracket", async () => {
    const slug = await drawn();
    await assertProblem(await call("PUT", seriesPath(slug, "/bracket"), { body: { template: "two-pools-of-four" } }), 401, "unauthorized");
    await assertProblem(await call("PUT", seriesPath(slug, "/bracket"), { token: "wrong", body: "{" }), 401, "unauthorized");
    await assertProblem(await call("PUT", `/tournaments/${slug}/series/no-such-series/bracket`, { ...asOrganizer, body: "{" }), 404, "not-found");
    await toFinals(slug);
    await assertInvalid(await setBracket(call, slug, { template: "two-pools-of-four", extra: 1 }), /unknown field `extra`/);
    await assertInvalid(await setBracket(call, slug, { template: "four-pools-of-eight" }), /^template: /);
    const problem = await assertProblem(await setBracket(call, slug, { template: "one-pool-of-six" }), 409, "not-in-pools");
    assert.match(problem.detail, /not finals$/, "the status before the pools");

    lastSlug += 1;
    const open = `brackets-${lastSlug}`;
    await createTournament(call, { slug: open });
    await createSeries(call, open);
    await moveTo(call, open, "registration");
    await assertProblem(await setBracket(call, open, { matches: crossedSemis() }), 409, "not-in-pools");
  });

  test("a result keeps the bracket; a new draw and a move remove it, as they remove the tiebreak", async () => {
    const slug = await drawn();
    await set(slug, { template: "two-pools-of-four" });
    const moved = await moveTeam(slug, "A", 101);
    assert.equal(moved.status, 200, "101 is in A already: nothing changes");
    await moved.body?.cancel();
    assert.equal((await bracketOf(slug)).template, "two-pools-of-four", "kept by a move that changes nothing");

    const redrawn = await call("POST", seriesPath(slug, "/draw"), { ...asOrganizer, body: { pool_size: 4 } });
    assert.equal(redrawn.status, 201, "drawn again");
    await redrawn.body?.cancel();
    assert.deepEqual(await bracketOf(slug), { matches: [] }, "removed by the new draw");
    assert.equal(await stored(slug), null, "series.bracket is NULL again");

    await set(slug, { matches: crossedSemis() });
    const move = await moveTeam(slug, "A", 102);
    assert.equal(move.status, 200, "102 moves to A");
    await move.body?.cancel();
    assert.deepEqual(await bracketOf(slug), { matches: [] }, "removed by the move");

    const other = await drawn();
    await set(other, { template: "two-pools-of-four" });
    const result = await recordResult(call, other, "A", 1, { teams: [101, 108], score: [40, 30] });
    assert.equal(result.status, 200, "a result");
    await result.body?.cancel();
    assert.equal((await bracketOf(other)).template, "two-pools-of-four", "a result changes no pool: the bracket stays");
  });
});

describe("DELETE /tournaments/:slug/series/:series/bracket", () => {
  test("removes the bracket, and answers 204 when the series has none", async () => {
    const slug = await drawn();
    await set(slug, { template: "two-pools-of-four" });
    for (const round of ["with a bracket", "without one"]) {
      const res = await call("DELETE", seriesPath(slug, "/bracket"), asOrganizer);
      assert.equal(res.status, 204, round);
      assert.equal(await res.text(), "", `${round}: no body`);
    }
    assert.deepEqual(await bracketOf(slug), { matches: [] }, "no bracket");
    assert.equal(await stored(slug), null, "series.bracket is NULL");
  });

  test("checks 401, then 404, then the status", async () => {
    const slug = await drawn();
    await set(slug, { template: "two-pools-of-four" });
    await assertProblem(await call("DELETE", seriesPath(slug, "/bracket")), 401, "unauthorized");
    await assertProblem(await call("DELETE", `/tournaments/${slug}/series/no-such-series/bracket`, asOrganizer), 404, "not-found");
    await toFinals(slug);
    const problem = await assertProblem(await call("DELETE", seriesPath(slug, "/bracket"), asOrganizer), 409, "not-in-pools");
    assert.match(problem.detail, /not finals$/);
    assert.equal((await bracketOf(slug)).template, "two-pools-of-four", "kept in finals");
  });
});

// A bracket and a move at once: the bracket carries the revision of the pools it was checked
// against, so D1 refuses it after the move, and the next attempt finds pool B with 3 teams, which
// two-pools-of-four does not fit. A move that comes after the bracket removes it. Either way, the
// series is left without a bracket.
describe("concurrent brackets and moves", () => {
  test("a bracket never outlives the pools it was checked against", async () => {
    for (let round = 0; round < 6; round += 1) {
      const slug = await drawn();
      const requests = [() => setBracket(call, slug, { template: "two-pools-of-four" }), () => moveTeam(slug, "A", 102)];
      const responses = await Promise.all((round % 2 === 0 ? requests : [...requests].reverse()).map((send) => send()));
      const statuses = [];
      for (const res of responses) {
        statuses.push(res.status);
        await res.body?.cancel();
      }
      const [bracket, move] = round % 2 === 0 ? statuses : [...statuses].reverse();
      assert.ok([200, 422].includes(bracket), `round ${round}: the bracket answers ${bracket}`);
      assert.equal(move, 200, `round ${round}: the move applies`);
      assert.equal(await stored(slug), null, `round ${round}: no bracket over the moved pools`);
    }
  });
});

// A bracket checked against two pools of six, and a redraw to three pools of four: the write
// carries the revision of the pools it was checked against, so it never lands on the new pools.
// If it applies first, the redraw clears it; if the redraw applies first, the retry sees a third
// pool no side takes and refuses it. Either way, no bracket survives on pools it does not fit.
describe("concurrent brackets and redraws", () => {
  test("a bracket never survives a redraw that changes its pools", async () => {
    for (let round = 0; round < 6; round += 1) {
      const slug = await drawn({ teams: 12, draw: { pools: 2 } });
      const requests = [
        () => setBracket(call, slug, { template: "two-pools-of-four" }),
        () =>
          call("POST", seriesPath(slug, "/draw"), {
            ...asOrganizer,
            body: { pools: 3 },
          }),
      ];
      const responses = await Promise.all(
        (round % 2 === 0 ? requests : [...requests].reverse()).map((send) => send()),
      );
      const statuses = [];
      for (const res of responses) {
        statuses.push(res.status);
        await res.body?.cancel();
      }
      const [bracket, redraw] = round % 2 === 0 ? statuses : [...statuses].reverse();
      assert.ok([200, 422].includes(bracket), `round ${round}: the bracket answers ${bracket}`);
      assert.equal(redraw, 201, `round ${round}: the redraw applies`);
      assert.equal(await stored(slug), null, `round ${round}: no bracket over the redrawn pools`);
    }
  });
});
