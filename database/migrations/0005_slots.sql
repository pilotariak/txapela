-- SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
-- SPDX-License-Identifier: Apache-2.0

-- Migration number: 0005 	 2026-11-29T09:00:00.000Z

-- The slots of the courts, and the slot of a match (pilotariak/txapela#9).
--
-- A slot is a court of the tournament at a civil date and a time of day, in Europe/Paris: its
-- public key is the number of its court (its position, from 1), its date YYYY-MM-DD and its time
-- HH:MM. The INTEGER PRIMARY KEY never leaves D1. Slots hang under the courts, not under the
-- pools, so that the final phase (#10) places its matches on them too. A tournament gets slots
-- once it has left draft, when its courts no longer change: a draft's PATCH rewrites its courts,
-- and never meets a slot.
--
-- A match references its slot. The unique index keeps a slot holding one match at most, whatever
-- the requests in flight. A new match starts without a slot, and deleting a match (a new draw, a
-- move) leaves its slot free. The foreign key is NO ACTION, checked at the end of the statement:
-- a slot that holds a match cannot be deleted alone, while deleting a tournament removes its
-- slots and its matches in the same statement.

CREATE TABLE slots (
  id       INTEGER PRIMARY KEY,
  court_id INTEGER NOT NULL REFERENCES courts(id) ON DELETE CASCADE,
  date     TEXT NOT NULL,                         -- YYYY-MM-DD, Europe/Paris
  time     TEXT NOT NULL,                         -- HH:MM, Europe/Paris
  UNIQUE (court_id, date, time)                   -- also the index of the calendar: court, then date
);

-- ADD COLUMN cannot carry UNIQUE: the index below does.
ALTER TABLE matches ADD COLUMN slot_id INTEGER REFERENCES slots(id);
CREATE UNIQUE INDEX matches_slot ON matches(slot_id);
