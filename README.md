# txapela

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://github.com/pilotariak/txapela/blob/main/LICENSE)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/pilotariak/txapela/badge)](https://scorecard.dev/viewer/?uri=github.com/pilotariak/txapela)

Pelota tournaments run by a club: a Cloudflare Worker in Rust and a D1 database for the registrations, series, pools,
matches on the courts, final phase and public results. Organizers write the data, and the results are public.

## Features

- Tournaments with their aire, courts, specialties and target scores, created as private drafts
- Series and teams of two players, registered by the organizer within the maximums of the series and the tournament
- Pools drawn in snake order of the seeds, away from the teams of the same club, with their round robins
- Results and forfeits checked against the target score, and standings computed from the matches
- A calendar of court slots, each pool match placed on one, read by ISO week
- A bracket per series for the final phase, copied from a template that txapela ships or written by the organizer,
  checked against the pools of the series
- Licence numbers and contacts of players for the organizer only, stored in the EU
- REST API under `/api/v1/`, RFC 9457 errors, and an OpenAPI 3.1 contract served at
  [`/api/v1/openapi.json`](https://txapela.pilotariak.com/api/v1/openapi.json)
- Cloudflare Worker written in Rust with [workers-rs](https://github.com/cloudflare/workers-rs), and a D1 database
  ([ADR-0001](docs/adr/0001-keep-tournament-data-out-of-frontis.md))

## Documentation

The documentation lives in [`docs/`](docs/README.md), organized by need:

- **Tutorials**: [Set up your development environment](docs/tutorials/development-environment.md), then
  [Run your first tournament](docs/tutorials/getting-started.md).
- **How-to guides**: [Set up the organizer token](docs/how-to/set-up-the-organizer-token.md),
  [Get the OpenAPI contract](docs/how-to/get-the-openapi-contract.md), [Add a D1 migration](docs/how-to/add-a-d1-migration.md),
  [Deploy txapela](docs/how-to/deploy.md).
- **Reference**: [Routes](docs/reference/routes.md), [API conventions](docs/reference/api.md),
  [Commands](docs/reference/commands.md), and the contract [`openapi.json`](openapi.json).
- **Explanation**: [Architecture](docs/explanation/architecture.md),
  [Tournament lifecycle](docs/explanation/tournament-lifecycle.md), [Architecture decision records](docs/adr/).

[AGENTS.md](AGENTS.md) holds the rules for contributors and coding agents.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
See [CONTRIBUTING](CONTRIBUTING.md).

## License

See [LICENSE](LICENSE).
