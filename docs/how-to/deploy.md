# Deploy txapela

Only the maintainer deploys txapela to `https://txapela.pilotariak.com`, and only the maintainer holds the production
organizer token.

## Before the first deploy

1. The D1 database `pilotariak-txapela` already exists. It was created once in the EU jurisdiction, so that the
   personal data of players is stored and processed in the EU, and its id is the `database_id` of `wrangler.toml`. The
   jurisdiction is set at creation and never changes: never create the database again.

2. Set the organizer secret, as [Set up the organizer token](set-up-the-organizer-token.md#in-production) describes.
   Until it is set, every organizer call answers 401.

## Deploy

```bash
make deploy
```

`make deploy` applies the pending D1 migrations to the remote database (`make migrate-remote`) first, then deploys the
Worker with `wrangler deploy`. In that order, a new route never runs against a schema that lacks its table.

On the first deploy, `wrangler deploy` attaches the Custom Domain `txapela.pilotariak.com`, declared in the `routes` of
`wrangler.toml`, and creates its DNS record and certificate on the `pilotariak.com` zone. A Custom Domain takes a bare
hostname, without a path or a wildcard.

## Check the deploy

```bash
curl -s https://txapela.pilotariak.com/api/v1/health                     # {"status":"ok"}
curl -s https://txapela.pilotariak.com/ | grep -o -m 1 'v[0-9]*\.[0-9]*\.[0-9]*' # the deployed version, v0.1.0
```

The landing page shows the version of the crate, which release-please sets from the conventional commits.
