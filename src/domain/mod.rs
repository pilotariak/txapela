// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Pure logic and types: no I/O, no clock, and no `worker` import, so `cargo test` runs them on
//! the host.
//!
//! A rule that depends on the time takes it as an argument: the routes of `api` read the Worker's
//! clock and pass it in. This module uses neither `api` nor `db`.

pub(crate) mod bracket;
pub(crate) mod calendar;
pub(crate) mod civil;
pub(crate) mod draw;
pub(crate) mod matches;
pub(crate) mod player;
pub(crate) mod pool;
pub(crate) mod round_robin;
pub(crate) mod rule;
pub(crate) mod score;
pub(crate) mod series;
pub(crate) mod slot;
pub(crate) mod slug;
pub(crate) mod standings;
pub(crate) mod status;
pub(crate) mod team;
pub(crate) mod token;
pub(crate) mod tournament;
