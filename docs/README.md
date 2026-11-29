# txapela documentation

txapela manages the Basque pelota tournaments that a club runs: registrations, series, pools, a calendar on the courts,
a final phase and public results. Organizers write the data, and the results are public.

This documentation follows the [Diátaxis framework](https://diataxis.fr/): each section answers one kind of need.

## Where to start

| I want to…                                          | Go to                       |
| --------------------------------------------------- | --------------------------- |
| Set up my machine, then run a first tournament      | [Tutorials](tutorials/)     |
| Get a task done: a token, the contract, a deploy    | [How-to guides](how-to/)    |
| Look up a problem type, a value or a command        | [Reference](reference/)     |
| Understand how txapela is built, and why            | [Explanation](explanation/) |

## Tutorials

- [Set up your development environment](tutorials/development-environment.md): install the tools, start the
  Worker, and run the checks and tests of a pull request.
- [Run your first tournament](tutorials/getting-started.md): start txapela locally, then create a tournament, register
  teams, draw the pools, place a match on a court and record its result.

## How-to guides

- [Set up the organizer token](how-to/set-up-the-organizer-token.md), locally and in production.
- [Get the OpenAPI contract](how-to/get-the-openapi-contract.md) and load it in an API client.
- [Add a D1 migration](how-to/add-a-d1-migration.md).
- [Deploy txapela](how-to/deploy.md) to production.

## Reference

- [Routes](reference/routes.md): every route, who may call it, and what it does.
- [API conventions](reference/api.md): authentication, formats, values and problem types.
- [Commands](reference/commands.md): the `make` targets.
- [`openapi.json`](../openapi.json): every route, body, response and error.

## Explanation

- [Architecture](explanation/architecture.md): the Worker, its layers, the contract and the data.
- [Tournament lifecycle](explanation/tournament-lifecycle.md): what an organizer can change at each status.
- [Architecture decision records](adr/): [ADR-0001](adr/0001-keep-tournament-data-out-of-frontis.md), keep tournament
  data out of Frontis.
