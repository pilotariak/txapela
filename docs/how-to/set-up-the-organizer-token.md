# Set up the organizer token

Every write route needs `Authorization: Bearer <token>`. The Worker reads the lowercase hexadecimal SHA-256 of the token
from the `ORGANIZER_TOKEN_SHA256` secret, and compares the two hashes in constant time. Without a valid secret, every
organizer call answers 401: txapela fails closed.

This is the interim check of [#5](https://github.com/pilotariak/txapela/issues/5), one token for every organizer.

## Compute the hash of a token

```bash
printf %s "$TOKEN" | shasum -a 256 | cut -d' ' -f1
```

Use `printf %s`, not `echo`: the newline that `echo` adds changes the hash, and every call then answers 401.

## For local development

1. Pick a throwaway token, never one you use elsewhere:

    ```bash
    TOKEN="local-organizer-token"
    ```

2. Give its hash to `wrangler dev`, in one of two ways:
    - on the command line, for one session:

        ```bash
        bun run dev --var ORGANIZER_TOKEN_SHA256:$(printf %s "$TOKEN" | shasum -a 256 | cut -d' ' -f1)
        ```

    - in `.dev.vars`, which git ignores and `wrangler dev` reads on every start:

        ```bash
        printf 'ORGANIZER_TOKEN_SHA256="%s"\n' "$(printf %s "$TOKEN" | shasum -a 256 | cut -d' ' -f1)" >> .dev.vars
        ```

3. Check it with a write that only the organizer can make. A tournament that does not exist answers 404 to the
    organizer, and 401 to anyone else:

    ```bash
    curl -s -o /dev/null -w '%{http_code}\n' -X DELETE http://localhost:8793/api/v1/tournaments/no-such-tournament \
      -H "Authorization: Bearer $TOKEN"
    ```

    `404` means the token is accepted. `401` means the hash does not match, or the Worker has no secret.

Never commit a token or its hash, and never put `ALLOWED_ORIGINS` in `.dev.vars`: `make dev` sets it.

## For the Worker tests

Nothing to do. `tests/worker.mjs` declares `ORGANIZER_TOKEN_SHA256` with the hash of a fictional token,
`ORGANIZER_TOKEN`, which the tests send. `startWorker({ bindings: { ORGANIZER_TOKEN_SHA256: undefined } })` starts a
Worker without the secret, to test that txapela fails closed.

## In production

Only the maintainer sets the production secret, and no file holds it.

1. Generate a long random token, and keep it in a password manager:

    ```bash
    TOKEN=$(openssl rand -hex 32)
    ```

2. Store its hash as the Worker secret. Wrangler prompts for the value: paste the hash.

    ```bash
    printf %s "$TOKEN" | shasum -a 256 | cut -d' ' -f1
    bunx wrangler secret put ORGANIZER_TOKEN_SHA256
    ```

3. Check it with a read: with the organizer token, the list of tournaments answers 200, drafts included; with any
    other token, it answers 401.

    ```bash
    curl -s -o /dev/null -w '%{http_code}\n' https://txapela.pilotariak.com/api/v1/tournaments \
      -H "Authorization: Bearer $TOKEN"
    ```

To change the token, put a new hash: the old token stops working at once.
