# Set up your development environment

In this tutorial, you install the tools that build txapela, start the Worker on your machine, and run every check that
a pull request must pass. The first run takes about 30 minutes, most of it compiling Rust; the next runs take a few
minutes.

## Install the tools

Install each tool, then check its version:

| Tool                                 | Version                                       | Check                   | Used by                                 |
| ------------------------------------ | --------------------------------------------- | ----------------------- | --------------------------------------- |
| [rustup](https://rustup.rs)          | any                                           | `rustup --version`      | the Rust toolchain                      |
| [Node.js](https://nodejs.org)        | 22.12 or later                                | `node --version`        | Wrangler and the Worker tests           |
| [bun](https://bun.sh)                | the `packageManager` of `package.json`, 1.4.4 | `bun --version`         | the JavaScript dependencies and scripts |
| [prek](https://github.com/j178/prek) | 0.5.6 or later                                | `prek --version`        | `make lint`                             |
| hawkeye                              | any                                           | `hawkeye --version`     | `make lint`: license headers            |
| taplo                                | any                                           | `taplo --version`       | `make lint`: TOML formatting            |
| cargo-audit                          | any                                           | `cargo audit --version` | `make lint`: RustSec advisories         |

Once rustup is installed, the last three come from crates.io:

```bash
cargo install --locked hawkeye taplo-cli cargo-audit
```

You do not install Rust itself: `rust-toolchain.toml` pins the toolchain (Rust 1.100.0, rustfmt, clippy and the
`wasm32-unknown-unknown` target), and rustup installs it in the next step.

## Install the dependencies

From the root of the repository:

```bash
make install
```

It runs four steps:

1. `rustup toolchain install`: the pinned Rust toolchain and its `wasm32-unknown-unknown` target.
2. `cargo install --locked worker-build@0.9.0`: the tool that compiles the crate into a Worker.
3. `cargo install --locked cargo-deny@0.22.0`: the checker of the crates' advisories and licenses.
4. `bun install`: Wrangler and Miniflare, at the exact versions of `bun.lock`.

## Start the Worker

1. Create the tables of the local database, in `.wrangler/state`:

    ```bash
    make migrate-local
    ```

2. Start the Worker:

    ```bash
    make dev
    ```

    The first start compiles the crate to WebAssembly. Wait for `Ready on http://localhost:8793`.

3. In another terminal, call it:

    ```bash
    curl -s http://localhost:8793/api/v1/health
    ```

    ```json
    {"status":"ok"}
    ```

    Open `http://localhost:8793/` in a browser: the landing page shows the version of txapela and its live status.

4. Stop the Worker with `Ctrl-C`. `make dev` pins its ports, 8793 for HTTP and 9244 for the inspector: when one is
   taken, it stops instead of moving to another one.

## Run the checks

A pull request must pass five checks, the same ones CI runs. Run them one by one, to see what each one does.

1. Formatting and lints, with every clippy warning denied, for the WebAssembly target:

    ```bash
    make check
    ```

2. The Rust documentation, private items included, with every rustdoc warning denied:

    ```bash
    make doc
    ```

3. The crates: RustSec advisories, licenses, banned crates and sources, as `deny.toml` sets them:

    ```bash
    make deny
    ```

    It ends with:

    ```text
    advisories ok, bans ok, licenses ok, sources ok
    ```

4. The tests:

    ```bash
    make test
    ```

    `make test` builds the Worker into `build/`, then runs two suites:
    - `cargo test`: the unit tests of the pure rules of `src/domain/`, on your machine, and the check that
      `openapi.json` still matches the code;
    - `bun run test`: the Worker tests of `tests/`, which load `build/` in Miniflare with a migrated D1 and call each
      route.

    Each suite ends with its count of passed and failed tests, such as:

    ```text
    test result: ok. 135 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.59s
    ℹ tests 382
    ℹ pass 382
    ℹ fail 0
    ```

    The counts grow with the code. Every test must pass.

5. The prek hooks on every file: license headers, formatting of TOML, YAML and Markdown, secrets, Rust lints and
   advisories:

    ```bash
    make lint
    ```

    Some hooks fix what they check, such as the license headers and the TOML formatting: if `make lint` changes a
    file, review the change, and run it again.

You can run the five at once, as a final check before you open a pull request:

```bash
make check doc deny test lint
```

## Run one test at a time

While you work on a change, run only the tests you need.

The Rust tests filter by path. For example, the rules of the slots:

```bash
cargo test --lib domain::slot
```

```text
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 121 filtered out; finished in 0.00s
```

A Worker test file runs on its own once the Worker is built:

```bash
make build
node --test tests/health.test.mjs
```

It ends with `ℹ pass 4` and `ℹ fail 0`.

Run `make build` again after each change of the Rust code: the Worker tests load `build/`, not the sources.

## What you learned

You installed the tools, started the Worker, and ran the five checks of a pull request, then a single test.

Next:

- [Run your first tournament](getting-started.md) through the API.
- Read [AGENTS.md](../../AGENTS.md) before you change the code: it holds the rules of each layer and of the tests.
- Sign off your commits, as [CONTRIBUTING](../../CONTRIBUTING.md) describes.
