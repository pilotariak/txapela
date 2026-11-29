// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

// The calendar (src/api/calendar.rs): every slot of a tournament grouped by ISO week, each with
// the match it holds, against a migrated D1 in Miniflare. Players and clubs are fictional.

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
  startApi,
} from "./worker.mjs";

let mf;
let call;

before(async () => {
  ({ mf, call } = await startApi());
});

after(async () => {
  await mf.dispose();
});

const asOrganizer = { token: ORGANIZER_TOKEN };

let lastSlug = 0;

const COURTS = [
  { number: 1, name: "Trinquet A" },
  { number: 2, name: "Trinquet B" },
];

function calendar(slug, query = "", options = {}) {
  return call("GET", `/tournaments/${slug}/calendar${query}`, options);
}

// "court date time match", the match as pool+number, or "-" for a free slot.
function cells(week) {
  return week.slots.map((slot) => `${slot.court.number} ${slot.date} ${slot.time} ${slot.match ? `${slot.match.pool}${slot.match.number}` : "-"}`);
}

async function assertInvalid(res, detail) {
  const body = await assertProblem(res, 422, "invalid-request");
  assert.match(body.detail ?? "", detail, `the detail names the rule: ${body.detail}`);
}

describe("GET /tournaments/:slug/calendar", () => {
  test("lists every slot by ISO week, then date, time and court, each with the match it holds", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await drawnTournament(call, slug);
    await defineSlots(call, slug, { to: "2027-04-18" });
    await (await placeMatch(call, slug, "A", 1, { court: 2, date: "2027-04-10", time: "10:00" })).body?.cancel();
    await (await placeMatch(call, slug, "B", 2, { court: 1, date: "2027-04-17", time: "14:00" })).body?.cancel();
    const res = await calendar(slug);
    assert.equal(res.status, 200);
    const body = await res.json();
    assert.deepEqual(body.courts, COURTS, "the courts of the tournament: the columns of the grid");
    assert.deepEqual(body.weeks.map((week) => week.week), ["2027-W14", "2027-W15"], "two weekends, two ISO weeks");
    assert.deepEqual(cells(body.weeks[0]), [
      "1 2027-04-10 10:00 -",
      "2 2027-04-10 10:00 A1",
      "1 2027-04-10 14:00 -",
      "1 2027-04-11 10:00 -",
      "2 2027-04-11 10:00 -",
      "1 2027-04-11 14:00 -",
    ]);
    assert.deepEqual(cells(body.weeks[1]).filter((cell) => !cell.endsWith("-")), ["1 2027-04-17 14:00 B2"]);
    assert.deepEqual(
      body.weeks[0].slots[1],
      {
        court: { number: 2, name: "Trinquet B" },
        date: "2027-04-10",
        time: "10:00",
        match: {
          series: "1re-serie-a",
          phase: "pool",
          pool: "A",
          number: 1,
          teams: [
            {
              number: 101,
              players: [
                { first_name: "Ane", last_name: "Exemple", club: "Club Exemple de Pelote" },
                { first_name: "Kepa", last_name: "Exemple", club: "Club Exemple de Pelote" },
              ],
            },
            {
              number: 108,
              players: [
                { first_name: "Xabi", last_name: "Exemple", club: "Club Exemple de Pelote" },
                { first_name: "Ziortza", last_name: "Exemple", club: "Club Exemple de Pelote" },
              ],
            },
          ],
          state: "scheduled",
        },
      },
      "the match with the public view of its teams",
    );
    assert.equal(body.weeks[0].slots[0].match, undefined, "a free slot has no match");
    const organizer = await (await calendar(slug, "", asOrganizer)).json();
    assert.deepEqual(organizer, body, "the organizer sees the same public view");
  });

  test("groups the dates of a year's end under the ISO week of their Thursday", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await moveTo(call, slug, "registration");
    await defineSlots(call, slug, {
      from: "2026-12-31",
      to: "2027-01-04",
      days: ["thursday", "friday", "monday"],
      courts: [{ court: 1, times: ["18:00"] }],
    });
    const { weeks } = await (await calendar(slug)).json();
    assert.deepEqual(
      weeks.map((week) => [week.week, week.slots.map((slot) => slot.date)]),
      [
        ["2026-W53", ["2026-12-31", "2027-01-01"]],
        ["2027-W01", ["2027-01-04"]],
      ],
      "2027-01-01 is in the last week of 2026",
    );
    const res = await calendar(slug, "?week=2026-W53");
    assert.equal(res.status, 200);
    assert.deepEqual((await res.json()).weeks.map((week) => week.week), ["2026-W53"]);
  });

  test("?week keeps one week, even without a slot", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await moveTo(call, slug, "registration");
    await defineSlots(call, slug, { to: "2027-04-18" });
    const one = await (await calendar(slug, "?week=2027-W15")).json();
    assert.deepEqual(one.weeks.map((week) => week.week), ["2027-W15"], "that week alone");
    assert.deepEqual(one.weeks[0].slots.map((slot) => slot.date), ["2027-04-17", "2027-04-17", "2027-04-17", "2027-04-18", "2027-04-18", "2027-04-18"]);
    const empty = await (await calendar(slug, "?week=2027-W20")).json();
    assert.deepEqual(empty, { courts: COURTS, weeks: [{ week: "2027-W20", slots: [] }] }, "a week without a slot");
    const other = await (await calendar(slug, "?other=1")).json();
    assert.equal(other.weeks.length, 2, "another query changes nothing");
  });

  for (const [what, query] of [
    ["a week the year does not have", "?week=2027-W53"],
    ["week 0", "?week=2027-W00"],
    ["a week without its zero", "?week=2027-W5"],
    ["a lowercase w", "?week=2027-w15"],
    ["a date", "?week=2027-04-10"],
    ["an empty week", "?week="],
    ["two weeks", "?week=2027-W14&week=2027-W15"],
  ]) {
    test(`${what} answers 422 invalid-request`, async () => {
      lastSlug += 1;
      const slug = `calendar-${lastSlug}`;
      await createTournament(call, { slug });
      await moveTo(call, slug, "registration");
      await assertInvalid(
        await calendar(slug, query),
        what === "two weeks" ? /^week: give it once$/ : /^week: is an ISO week YYYY-Www that its year has, such as 2027-W14$/,
      );
    });
  }

  test("is empty until slots are defined", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await moveTo(call, slug, "registration");
    assert.deepEqual(await (await calendar(slug)).json(), { courts: COURTS, weeks: [] });
  });

  test("the calendar of a draft is invisible without the token: 404 as for an unknown tournament", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await assertProblem(await calendar(slug), 404, "not-found");
    await assertProblem(await calendar("no-such-tournament"), 404, "not-found");
    const res = await calendar(slug, "", asOrganizer);
    assert.equal(res.status, 200, "the organizer sees it");
    assert.deepEqual(await res.json(), { courts: COURTS, weeks: [] }, "a draft has no slots");
  });

  test("checks 401, then 404, then the query", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await assertProblem(await calendar(slug, "?week=x", { token: "wrong-token" }), 401, "unauthorized");
    await assertProblem(await calendar(slug, "?week=x"), 404, "not-found");
    await assertInvalid(await calendar(slug, "?week=x", asOrganizer), /^week: /);
  });

  test("other methods on the calendar answer 405", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    for (const method of ["POST", "PUT", "PATCH", "DELETE"]) {
      await assertProblem(await call(method, `/tournaments/${slug}/calendar`, asOrganizer), 405, "method-not-allowed");
    }
  });
});

describe("the matches the calendar shows", () => {
  test("a match of another series shows its own slug and public teams", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, {
      slug,
      specialties: [
        { specialty: "paleta_gomme_creuse", target_score: 40 },
        { specialty: "paleta_gomme_pleine", target_score: 30 },
      ],
    });
    await createSeries(call, slug);
    await createSeries(call, slug, {
      slug: "2e-serie-b",
      name: "2e Série B",
      specialty: "paleta_gomme_pleine",
      number_block: 200,
      position: 2,
      max_teams: 16,
    });
    await createTeams(call, slug, { count: 4, first: 201, series: "2e-serie-b" });
    await moveTo(call, slug, "pools");
    const draw = await call("POST", `/tournaments/${slug}/series/2e-serie-b/draw`, {
      ...asOrganizer,
      body: { pool_size: 4 },
    });
    assert.equal(draw.status, 201, "the second series is drawn");
    await draw.body?.cancel();
    await defineSlots(call, slug);
    const placed = await call("PUT", `/tournaments/${slug}/series/2e-serie-b/pools/A/matches/1/slot`, {
      ...asOrganizer,
      body: { court: 2, date: "2027-04-10", time: "10:00" },
    });
    assert.equal(placed.status, 200, "a match of the second series is placed");
    await placed.body?.cancel();
    const { weeks } = await (await calendar(slug)).json();
    const held = weeks[0].slots.filter((slot) => slot.match !== undefined);
    assert.deepEqual(held.map((slot) => slot.match.series), ["2e-serie-b"], "the slug of the series of the match");
    assert.deepEqual(
      held[0].match,
      {
        series: "2e-serie-b",
        phase: "pool",
        pool: "A",
        number: 1,
        teams: [
          {
            number: 201,
            players: [
              { first_name: "Ane", last_name: "Exemple", club: "Club Exemple de Pelote" },
              { first_name: "Kepa", last_name: "Exemple", club: "Club Exemple de Pelote" },
            ],
          },
          {
            number: 204,
            players: [
              { first_name: "Eneko", last_name: "Exemple", club: "Club Exemple de Pelote" },
              { first_name: "Garazi", last_name: "Exemple", club: "Club Exemple de Pelote" },
            ],
          },
        ],
        state: "scheduled",
      },
      "the public view of the match, with the teams of the second series",
    );
  });

  test("a played match shows its state, never its score or its forfeit", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await drawnTournament(call, slug);
    await defineSlots(call, slug);
    await (await placeMatch(call, slug, "A", 1, { court: 1, date: "2027-04-10", time: "10:00" })).body?.cancel();
    const result = await recordResult(call, slug, "A", 1, { teams: [101, 108], score: [40, 30] });
    assert.equal(result.status, 200, "the match is played");
    await result.body?.cancel();
    const { weeks } = await (await calendar(slug)).json();
    const game = weeks[0].slots.find((slot) => slot.match !== undefined).match;
    assert.equal(game.state, "played", "the state follows the result");
    assert.deepEqual(Object.keys(game).sort(), ["number", "phase", "pool", "series", "state", "teams"], "no score or forfeit in the calendar");
  });

  test("the week of the last days of a year follows the Thursday of 2025", async () => {
    lastSlug += 1;
    const slug = `calendar-${lastSlug}`;
    await createTournament(call, { slug });
    await moveTo(call, slug, "registration");
    await defineSlots(call, slug, {
      from: "2024-12-29",
      to: "2025-01-05",
      days: ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"],
      courts: [{ court: 1, times: ["10:00"] }],
    });
    const { weeks } = await (await calendar(slug)).json();
    assert.deepEqual(
      weeks.map((week) => [week.week, week.slots.map((slot) => slot.date)]),
      [
        ["2024-W52", ["2024-12-29"]],
        ["2025-W01", ["2024-12-30", "2024-12-31", "2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05"]],
      ],
      "2024-12-30 opens 2025-W01, while 2024-12-29 closes 2024-W52",
    );
  });
});
