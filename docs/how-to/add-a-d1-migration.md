# Add a D1 migration

The schema of the D1 database `pilotariak-txapela` lives in `database/migrations/`, one SQL file per change, applied in
order by wrangler. Never edit a migration that has been applied remotely: add a new one.

## Create the file

1. Create the migration:

    ```bash
    bunx wrangler d1 migrations create pilotariak-txapela "<what it changes>"
    ```

    Wrangler writes the next numbered file, for example `database/migrations/0006_<what_it_changes>.sql`.

2. Add the license header at the top of the file, from `hack/header.txt`, with SQL comments:

    ```sql
    -- SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
    -- SPDX-License-Identifier: Apache-2.0
    ```

3. Write the SQL. Follow the rules of the schema:
    - A value from a fixed list (a status, a phase, a state) is a `TEXT` column without `CHECK`, parsed by a Rust enum
      of `src/domain/`: a new value is then a code change, not a table rebuild.
    - Declare the foreign keys, with `ON DELETE CASCADE` where a child must go with its parent.
    - SQLite cannot add a `UNIQUE` column with `ALTER TABLE … ADD COLUMN`: add the column, then a
      `CREATE UNIQUE INDEX`. Do not rebuild a table that holds data.

## Apply it locally

```bash
make migrate-local   # apply the pending migrations to .wrangler/state
make migrate-list    # list the applied and pending migrations
make db-local SQL="SELECT name FROM sqlite_master WHERE type = 'table'"
```

## Test it

The Worker tests apply every migration to an empty D1 before they run (`applyMigrations()` in `tests/worker.mjs`). Add
a test to `tests/database.test.mjs` for what the migration guarantees: a new table, a foreign key, a unique key, a
cascade. Then run the whole suite:

```bash
make test
```

## Apply it remotely

Only the maintainer applies migrations to the remote database. `make deploy` runs `make migrate-remote`, then deploys
the Worker, so a new route never runs against a schema that lacks its table.
