# Commands

The `make` targets of the repository. `make help` prints the same list from the `Makefile`. Each target that runs a
JavaScript tool calls the `package.json` script of the same name through bun.

| Target                   | What it does                                                                                                 |
| ------------------------ | ------------------------------------------------------------------------------------------------------------ |
| `make help`              | Display the list of targets                                                                                  |
| `make install`           | Install the Rust toolchain, worker-build, cargo-deny and the bun dependencies                                |
| `make build`             | Build the Worker into `build/` with worker-build                                                             |
| `make dev`               | Start the local Worker with `wrangler dev` on `http://localhost:8793`, for Kancha on `http://localhost:8081` |
| `make check`             | Check formatting, and run clippy on `wasm32-unknown-unknown`                                                 |
| `make doc`               | Build the Rust documentation, private items included, and fail on any rustdoc warning                        |
| `make deny`              | Check the crates with cargo-deny: advisories, licenses, bans and sources (`deny.toml`)                       |
| `make test`              | Build the Worker, run the Rust tests (the `openapi.json` check included), then the Worker tests              |
| `make openapi`           | Regenerate `openapi.json` from the `#[utoipa::path]` annotations                                             |
| `make lint`              | Run the prek hooks on every file                                                                             |
| `make migrate-local`     | Apply the D1 migrations to the local database, in `.wrangler/state`                                          |
| `make migrate-remote`    | Apply the D1 migrations to the remote database                                                               |
| `make migrate-list`      | List the applied and pending migrations of the local database                                                |
| `make db-local SQL="…"`  | Run SQL on the local database                                                                                |
| `make db-remote SQL="…"` | Run SQL on the remote database                                                                               |
| `make deploy`            | Apply the D1 migrations remotely, then deploy the Worker (maintainer only)                                   |
| `make clean`             | Clean the project                                                                                            |

The local Worker pins its ports in `wrangler.toml`: 8793 for HTTP and 9244 for the inspector. When a port is taken,
`make dev` stops instead of moving to another one.
