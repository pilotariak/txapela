// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

// The slots API (src/api/slots.rs): slots defined in bulk, added and removed one at a time, once
// the tournament has left draft, against a migrated D1 in Miniflare. Venues and players are
// fictional.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import {
  ORGANIZER_TOKEN,
  assertProblem,
  createTournament,
  defineSlots,
  drawnTournament,
  moveTo,
  placeMatch,
  seriesPath,
  slotsBody,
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

// A tournament in `status` with the two courts of the fixture, Trinquet A and Trinquet B.
async function tournament(status = "registration") {
  lastSlug += 1;
  const slug = `slots-${lastSlug}`;
  await createTournament(call, { slug });
  await moveTo(call, slug, status);
  return slug;
}

// The slots of a tournament as D1 holds them: "court date time", in the order of the calendar.
async function stored(slug) {
  const { results } = await db
    .prepare(
      `SELECT c.position AS court, sl.date AS date, sl.time AS time FROM slots sl
       JOIN courts c ON c.id = sl.court_id JOIN tournaments t ON t.id = c.tournament_id
       WHERE t.slug = ? ORDER BY sl.date, sl.time, c.position`,
    )
    .bind(slug)
    .all();
  return results.map(({ court, date, time }) => `${court} ${date} ${time}`);
}

async function assertInvalid(res, detail) {
  const body = await assertProblem(res, 422, "invalid-request");
  assert.match(body.detail ?? "", detail, `the detail names the rule: ${body.detail}`);
  return body;
}

function slotPath(slug, court, date, time) {
  return `/tournaments/${slug}/slots/${court}/${date}/${time}`;
}

const WEEKEND = [
  "1 2027-04-10 10:00",
  "2 2027-04-10 10:00",
  "1 2027-04-10 14:00",
  "1 2027-04-11 10:00",
  "2 2027-04-11 10:00",
  "1 2027-04-11 14:00",
];

describe("POST /tournaments/:slug/slots", () => {
  test("defines each time of each court on each day of the range", async () => {
    const slug = await tournament();
    const res = await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: slotsBody() });
    assert.equal(res.status, 200);
    assert.deepEqual(await res.json(), { added: 6, existing: 0 }, "two days of three slots");
    assert.deepEqual(await stored(slug), WEEKEND, "stored");
  });

  test("keeps the slots that exist, so that a definition can be sent again", async () => {
    const slug = await tournament();
    await defineSlots(call, slug);
    assert.deepEqual(await defineSlots(call, slug), { added: 0, existing: 6 }, "the same definition again");
    assert.deepEqual(
      await defineSlots(call, slug, { courts: [{ court: 1, times: ["10:00", "16:00"] }] }),
      { added: 2, existing: 2 },
      "an overlapping definition adds the new slots only",
    );
    assert.deepEqual(
      await stored(slug),
      [...WEEKEND.slice(0, 3), "1 2027-04-10 16:00", ...WEEKEND.slice(3), "1 2027-04-11 16:00"],
      "stored",
    );
  });

  test("ignores the dates of the tournament", async () => {
    const slug = await tournament();
    assert.deepEqual(
      await defineSlots(call, slug, { from: "2026-12-31", to: "2027-01-04", days: ["thursday", "friday", "monday"] }),
      { added: 9, existing: 0 },
      "three days before the registration opens",
    );
  });

  test("answers 409 still-a-draft while the tournament is a draft, then defines slots in every other status", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await createTournament(call, { slug });
    const problem = await assertProblem(
      await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: slotsBody() }),
      409,
      "still-a-draft",
    );
    assert.equal(
      problem.detail,
      "status: slots are defined once the tournament has left draft, when its courts no longer change",
    );
    assert.deepEqual(await stored(slug), [], "nothing written");
    for (const status of ["registration", "pools", "finals", "finished"]) {
      const moved = await call("PATCH", `/tournaments/${slug}`, { ...asOrganizer, body: { status } });
      assert.equal(moved.status, 200, `moved to ${status}`);
      await moved.body?.cancel();
      const res = await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: slotsBody() });
      assert.equal(res.status, 200, `slots in ${status}`);
      await res.body?.cancel();
    }
  });

  const invalid = [
    ["a date that is not YYYY-MM-DD", { from: "10/04/2027" }, /^from: is a date YYYY-MM-DD$/],
    ["a day that does not exist", { to: "2027-02-30" }, /^to: is a date YYYY-MM-DD$/],
    ["a time past 23:59", { courts: [{ court: 1, times: ["24:00"] }] }, /^courts\[0\]\.times: each is a time HH:MM from 00:00 to 23:59$/],
    ["a time without its zero", { courts: [{ court: 2, times: ["9:00"] }] }, /^courts\[0\]\.times: each is a time HH:MM/],
    ["an unknown day", { days: ["samedi"] }, /^unknown variant `samedi`, expected one of `monday`/],
    ["an unknown field", { weeks: 2 }, /^unknown field `weeks`/],
    ["a null", { to: null }, /^to cannot be null$/],
    ["a court that is not a number", { courts: [{ court: "Trinquet A", times: ["10:00"] }] }, /^invalid type, expected i64$/],
    ["no days", { days: [] }, /^days: holds at least one day of the week$/],
    ["a day twice", { days: ["saturday", "saturday"] }, /^days: holds each day once$/],
    ["no courts", { courts: [] }, /^courts: holds at least one court$/],
    ["a court the tournament does not have", { courts: [{ court: 3, times: ["10:00"] }] }, /^courts: each court is the number of a court of the tournament, from 1 to 2$/],
    ["a court twice", { courts: [{ court: 1, times: ["10:00"] }, { court: 1, times: ["14:00"] }] }, /^courts: holds each court once$/],
    ["a court without times", { courts: [{ court: 1, times: [] }] }, /^courts: each court holds at least one time$/],
    ["a time twice", { courts: [{ court: 1, times: ["10:00", "10:00"] }] }, /^courts: each court holds each time once$/],
    ["a range that ends before it starts", { from: "2027-04-11", to: "2027-04-10" }, /^to: is on or after from$/],
    ["a range without the days", { from: "2027-04-12", to: "2027-04-16" }, /^days: none of them falls from from to to$/],
    [
      "more than 1000 slots",
      { from: "2027-01-01", to: "2027-12-31", days: ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"], courts: [{ court: 1, times: ["10:00", "14:00", "18:00"] }] },
      /^slots: a definition holds at most 1000 slots: define the others in another request$/,
    ],
  ];
  for (const [what, changes, detail] of invalid) {
    test(`${what} answers 422 invalid-request`, async () => {
      const slug = await tournament();
      await assertInvalid(await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: slotsBody(changes) }), detail);
      assert.deepEqual(await stored(slug), [], "nothing written");
    });
  }

  test("checks 401, then 404, then the body, then the status, then the rules", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await createTournament(call, { slug });
    const path = `/tournaments/${slug}/slots`;
    await assertProblem(await call("POST", path, { body: "{" }), 401, "unauthorized");
    await assertProblem(await call("POST", path, { token: "wrong-token", body: slotsBody() }), 401, "unauthorized");
    await assertProblem(await call("POST", "/tournaments/no-such-tournament/slots", { ...asOrganizer, body: "{" }), 404, "not-found");
    await assertInvalid(await call("POST", path, { ...asOrganizer, body: "{" }), /^the body is not JSON$/);
    await assertProblem(
      await call("POST", path, { ...asOrganizer, body: slotsBody({ courts: [{ court: 9, times: ["10:00"] }] }) }),
      409,
      "still-a-draft",
    );
  });

  test("other methods on the slots answer 405", async () => {
    const slug = await tournament();
    for (const method of ["GET", "PUT", "PATCH", "DELETE"]) {
      await assertProblem(await call(method, `/tournaments/${slug}/slots`, asOrganizer), 405, "method-not-allowed");
    }
  });
});

describe("PUT /tournaments/:slug/slots/:court/:date/:time", () => {
  test("adds one slot: 201, then 200 when it exists", async () => {
    const slug = await tournament();
    const res = await call("PUT", slotPath(slug, 2, "2027-04-14", "19:30"), asOrganizer);
    assert.equal(res.status, 201);
    const slot = { court: { number: 2, name: "Trinquet B" }, date: "2027-04-14", time: "19:30" };
    assert.deepEqual(await res.json(), slot, "the slot with the name of its court");
    const again = await call("PUT", slotPath(slug, 2, "2027-04-14", "19:30"), asOrganizer);
    assert.equal(again.status, 200, "it exists: kept");
    assert.deepEqual(await again.json(), slot);
    assert.deepEqual(await stored(slug), ["2 2027-04-14 19:30"], "one slot");
  });

  test("reads a colon sent percent-encoded", async () => {
    const slug = await tournament();
    for (const time of ["18%3A00", "18%3a00"]) {
      const res = await call("PUT", slotPath(slug, 1, "2027-04-14", time), asOrganizer);
      assert.ok([200, 201].includes(res.status), `${time}: ${res.status}`);
      assert.equal((await res.json()).time, "18:00", `${time} is 18:00`);
    }
    assert.deepEqual(await stored(slug), ["1 2027-04-14 18:00"], "one slot");
  });

  test("a court, date or time that cannot be one answers 404", async () => {
    const slug = await tournament();
    for (const [court, date, time] of [
      [3, "2027-04-14", "18:00"],
      [0, "2027-04-14", "18:00"],
      ["01", "2027-04-14", "18:00"],
      ["A", "2027-04-14", "18:00"],
      [1, "2027-02-30", "18:00"],
      [1, "14-04-2027", "18:00"],
      [1, "2027-04-14", "24:00"],
      [1, "2027-04-14", "1800"],
      [1, "2027-04-14", "18%2000"],
    ]) {
      await assertProblem(await call("PUT", slotPath(slug, court, date, time), asOrganizer), 404, "not-found");
    }
    await assertProblem(await call("PUT", slotPath("no-such-tournament", 1, "2027-04-14", "18:00"), asOrganizer), 404, "not-found");
    assert.deepEqual(await stored(slug), [], "nothing written");
  });

  test("checks 401, then 404, then the status", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await createTournament(call, { slug });
    await assertProblem(await call("PUT", slotPath(slug, 9, "2027-04-14", "18:00")), 401, "unauthorized");
    await assertProblem(await call("PUT", slotPath(slug, 9, "2027-04-14", "18:00"), asOrganizer), 404, "not-found");
    await assertProblem(await call("PUT", slotPath(slug, 1, "2027-04-14", "18:00"), asOrganizer), 409, "still-a-draft");
    assert.deepEqual(await stored(slug), [], "nothing written");
  });

  test("GET, POST and PATCH on a slot answer 405", async () => {
    const slug = await tournament();
    for (const method of ["GET", "POST", "PATCH"]) {
      await assertProblem(await call(method, slotPath(slug, 1, "2027-04-10", "10:00"), asOrganizer), 405, "method-not-allowed");
    }
  });
});

describe("DELETE /tournaments/:slug/slots/:court/:date/:time", () => {
  test("removes one slot, and changes nothing for a slot that does not exist", async () => {
    const slug = await tournament();
    await defineSlots(call, slug);
    const res = await call("DELETE", slotPath(slug, 1, "2027-04-10", "14:00"), asOrganizer);
    assert.equal(res.status, 204);
    assert.deepEqual(await stored(slug), WEEKEND.filter((slot) => slot !== "1 2027-04-10 14:00"), "the others stay");
    const again = await call("DELETE", slotPath(slug, 1, "2027-04-10", "14%3A00"), asOrganizer);
    assert.equal(again.status, 204, "nothing left to remove");
    assert.equal((await stored(slug)).length, 5, "nothing else removed");
  });

  test("a slot that holds a match answers 409 slot-taken until the match leaves it", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await drawnTournament(call, slug);
    await defineSlots(call, slug);
    const placed = await placeMatch(call, slug, "A", 1, { court: 1, date: "2027-04-10", time: "10:00" });
    assert.equal(placed.status, 200, "match A1 placed");
    await placed.body?.cancel();
    const problem = await assertProblem(await call("DELETE", slotPath(slug, 1, "2027-04-10", "10:00"), asOrganizer), 409, "slot-taken");
    assert.equal(problem.detail, "slot: holds match 1 of pool A of series 1re-serie-a", "the detail names the match");
    assert.equal((await stored(slug)).length, 6, "the slot stays");
    const unplaced = await call("DELETE", seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer);
    assert.equal(unplaced.status, 200, "match A1 leaves its slot");
    await unplaced.body?.cancel();
    const res = await call("DELETE", slotPath(slug, 1, "2027-04-10", "10:00"), asOrganizer);
    assert.equal(res.status, 204, "a free slot goes");
    assert.equal((await stored(slug)).length, 5);
  });

  test("checks 401, then 404, then the status", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await createTournament(call, { slug });
    await assertProblem(await call("DELETE", slotPath(slug, 1, "2027-04-14", "18:00"), { token: "wrong-token" }), 401, "unauthorized");
    await assertProblem(await call("DELETE", slotPath(slug, 3, "2027-04-14", "18:00"), asOrganizer), 404, "not-found");
    await assertProblem(await call("DELETE", slotPath(slug, 1, "2027-04-14", "18:00"), asOrganizer), 409, "still-a-draft");
  });
});

// Boundaries of a definition and the life of a slot that holds a match.
describe("slot boundaries", () => {
  test("a definition of exactly 1000 slots is accepted, one more is refused", async () => {
    const slug = await tournament();
    const atCap = slotsBody({
      from: "2027-01-01",
      to: "2027-04-10", // 100 civil days, including both ends
      days: ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
      courts: [
        { court: 1, times: ["08:00", "10:00", "14:00", "16:00", "18:00"] },
        { court: 2, times: ["08:00", "10:00", "14:00", "16:00", "18:00"] },
      ],
    });
    const res = await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: atCap });
    assert.equal(res.status, 200, "the cap itself is allowed");
    assert.deepEqual(await res.json(), { added: 1000, existing: 0 }, "a thousand slots written");
    assert.equal((await stored(slug)).length, 1000, "all of them are stored");
    await assertInvalid(
      await call("POST", `/tournaments/${slug}/slots`, { ...asOrganizer, body: { ...atCap, to: "2027-04-11" } }),
      /^slots: a definition holds at most 1000 slots/,
    );
    assert.equal((await stored(slug)).length, 1000, "the refused definition wrote nothing");
  });

  test("a repeated definition keeps the match a slot holds", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await drawnTournament(call, slug);
    await defineSlots(call, slug);
    const placed = await placeMatch(call, slug, "A", 1, { court: 1, date: "2027-04-10", time: "10:00" });
    assert.equal(placed.status, 200, "match A1 placed");
    await placed.body?.cancel();
    await defineSlots(call, slug);
    await defineSlots(call, slug, { courts: [{ court: 1, times: ["10:00", "16:00"] }] });
    const { results } = await db
      .prepare(
        `SELECT x.number AS number FROM matches x JOIN series s ON s.id = x.series_id
         JOIN tournaments t ON t.id = s.tournament_id JOIN slots sl ON sl.id = x.slot_id
         JOIN courts c ON c.id = sl.court_id
         WHERE t.slug = ? AND c.position = 1 AND sl.date = '2027-04-10' AND sl.time = '10:00'`,
      )
      .bind(slug)
      .all();
    assert.deepEqual(results, [{ number: 1 }], "the slot still holds match 1 of pool A");
  });

  test("a slot holding a match cannot be removed after pools, not even in finals", async () => {
    lastSlug += 1;
    const slug = `slots-${lastSlug}`;
    await drawnTournament(call, slug);
    await defineSlots(call, slug);
    const placed = await placeMatch(call, slug, "A", 1, { court: 2, date: "2027-04-10", time: "10:00" });
    assert.equal(placed.status, 200, "match A1 placed");
    await placed.body?.cancel();
    const toFinals = await call("PATCH", `/tournaments/${slug}`, { ...asOrganizer, body: { status: "finals" } });
    assert.equal(toFinals.status, 200, "moved from pools to finals");
    await toFinals.body?.cancel();
    await assertProblem(
      await call("DELETE", slotPath(slug, 2, "2027-04-10", "10:00"), asOrganizer),
      409,
      "slot-taken",
    );
    assert.ok((await stored(slug)).includes("2 2027-04-10 10:00"), "the slot stays");
    const unplaced = await call("DELETE", seriesPath(slug, "/pools/A/matches/1/slot"), asOrganizer);
    await assertProblem(unplaced, 409, "not-in-pools");
    const still = await call("GET", seriesPath(slug, "/pools/A/matches/1"));
    assert.deepEqual(
      (await still.json()).slot,
      { court: { number: 2, name: "Trinquet B" }, date: "2027-04-10", time: "10:00" },
      "the match cannot leave its slot in finals",
    );
  });
});

// A removal and a placement of the same slot at once: D1 checks that the slot is free in the
// statement that removes it, and that it exists in the statement that places the match.
describe("concurrent removals and placements", () => {
  test("a slot is removed, or holds the match, never both", async () => {
    for (let round = 0; round < 6; round += 1) {
      lastSlug += 1;
      const slug = `slots-${lastSlug}`;
      await drawnTournament(call, slug);
      await defineSlots(call, slug);
      const remove = () => call("DELETE", slotPath(slug, 1, "2027-04-10", "10:00"), asOrganizer);
      const place = () => placeMatch(call, slug, "A", 1, { court: 1, date: "2027-04-10", time: "10:00" });
      const responses = await Promise.all(round % 2 === 0 ? [remove(), place()] : [place(), remove()]);
      const [removed, placed] = round % 2 === 0 ? responses : [responses[1], responses[0]];
      const holder = await db
        .prepare(
          `SELECT x.number AS number FROM matches x JOIN series s ON s.id = x.series_id
           JOIN tournaments t ON t.id = s.tournament_id WHERE t.slug = ? AND x.slot_id IS NOT NULL`,
        )
        .bind(slug)
        .all();
      const kept = (await stored(slug)).includes("1 2027-04-10 10:00");
      if (placed.status === 200) {
        await placed.body?.cancel();
        await assertProblem(removed, 409, "slot-taken");
        assert.ok(kept, `round ${round}: the slot holds the match`);
        assert.deepEqual(holder.results, [{ number: 1 }], `round ${round}: match A1 on the slot`);
      } else {
        assert.equal(removed.status, 204, `round ${round}: the slot went first`);
        await assertInvalid(placed, /^court, date, time: the tournament has no such slot: define it first$/);
        assert.ok(!kept, `round ${round}: the slot is gone`);
        assert.deepEqual(holder.results, [], `round ${round}: no match lost its way`);
      }
    }
  });
});
