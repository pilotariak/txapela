# Tournament lifecycle

A tournament moves through five statuses, one step forward at a time, through `PATCH {"status": …}`:

```text
draft → registration → pools → finals → finished
```

Any other change, the current status included, answers 409 `invalid-transition`. There is no step back: each status
freezes something that the next ones rely on.

## Draft: shape the tournament

A new tournament is a draft, and a draft is never public: without the organizer token, it and everything under it
answer 404.

The draft is the only status where the organizer changes the frame of the tournament: its aire, specialties and target
scores, points, ranking and courts. They define what a valid score is, how teams are ranked and where matches are
played. Once teams have played, changing them would change the meaning of results already recorded. Outside draft,
touching them answers 409 `not-a-draft`, even with their current value. Only a draft can be deleted.

Series and teams can already be created in draft, but slots cannot: a draft's courts are replaced whole on each change,
so slots attached to them would vanish.

## Registration: fill the series

The tournament is public. The organizer creates series, registers teams, withdraws a team or registers it again, as
long as the series and the tournament have room. Each limit is checked in the statement that writes, so two
concurrent registrations never take the last place twice.

The organizer can also define the slots of the courts, which no longer change.

## Pools: play the round robins

Moving to `pools` closes the registrations: series and teams no longer come or go (409 `registration-closed`). The
teams of each series are therefore fixed, and the draw can use them.

In this status only, the organizer:

- draws each series into pools of 4 to 6 teams, and moves a team between pools, until the first result of the series;
- places the matches on the slots, moves them, removes them from their slot;
- records and corrects results and forfeits;
- orders teams level on points and goal average with a tiebreak;
- sets the bracket of each series, once it is drawn.

A team that withdraws now stays in its pool, and the organizer records each of its remaining matches as a forfeit.

The standings are computed from the matches on every read, never stored, so a corrected score updates them at once.

### The bracket of a series

The best teams of each series then play a knockout phase: barrages when needed, quarter-finals, semi-finals and the
final. Formats differ from one tournament to the next, and the series of one tournament do not have the same number of
pools or teams, so the organizer chooses the bracket of each series: a template that txapela ships (listed by
`GET /api/v1/bracket-templates`, with the pools each one fits), or a bracket of their own.

A bracket is data. Each match has a key (`B1`, `QF1`, `SF1`, `F`…), a phase and two sides. A side is a pool rank,
"pool A, rank 1", or the winner of an earlier match, "winner of QF1": never the loser of one, so there is no
third-place match, and the winner of the final wins the series. The series keeps its own copy of the bracket, with the
name of the template it came from: a template that changes later never changes a tournament.

The bracket is checked against the pools of the series: every pool and rank it names exists, no pool rank comes twice,
every pool sends at least one team, every match but the final sends its winner to exactly one later match, of a later
phase (a barrage may also feed another barrage), with no cycle and one final. A bracket that breaks a rule answers 422,
which names the broken place by its index, such as `matches[3].sides[1].rank`.

Because the bracket depends on the pools, a new draw or a move of a team removes it, as it removes the tiebreak; a
result changes no pool and keeps it. The bracket holds no team yet: filling it from the standings, and playing its
matches, come with the second part of [#10](https://github.com/pilotariak/txapela/issues/10).

## Finals and finished

`finals` freezes the pools: draws, moves, placements, results, tiebreaks and bracket changes answer 409
`not-in-pools`, so the final phase starts from standings that no longer change. Playing the final phase (filling the
bracket from the pool ranks, its matches and their results) comes with the second part of
[#10](https://github.com/pilotariak/txapela/issues/10). `finished` closes the tournament.

## What stays editable

Some fields carry no rule that other data depends on, so they stay editable in every status: the name, organizing
club, venue, dates, fee and maximum teams of the tournament (within the rules), the name and position of a series, and
the players and fee of a team.
