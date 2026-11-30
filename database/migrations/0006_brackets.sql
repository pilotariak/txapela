-- SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
-- SPDX-License-Identifier: Apache-2.0

-- Migration number: 0006 	 2026-11-29T16:00:00.000Z

-- The bracket of a series (pilotariak/txapela#10).
--
-- The organizer chooses the bracket of each series once it is drawn: a template that txapela
-- ships, or a bracket of their own. The series keeps its own copy, as JSON: its matches, each with
-- a key, a phase and two sides (a pool rank or the winner of another match), and the name of the
-- template it was copied from. A template that changes never changes a series. NULL: the series
-- has no bracket.
--
-- src/domain/ parses and checks the JSON, as it parses the TEXT enums: a new form is a code change,
-- not a table rebuild. A bracket is checked against the pools of its series: a new draw or a move,
-- which change the pools, sets it back to NULL in its own batch, under the same guard.
ALTER TABLE series ADD COLUMN bracket TEXT;
