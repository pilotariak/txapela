# Get the OpenAPI contract

`openapi.json` is the contract of the API, OpenAPI 3.1: every route, body, response and error. The Worker serves the
committed file, unchanged, at `GET /api/v1/openapi.json`, without a token.

## Download it

From the local Worker started with `make dev`:

```bash
curl -s http://localhost:8793/api/v1/openapi.json -o openapi-local.json
```

From production:

```bash
curl -s https://txapela.pilotariak.com/api/v1/openapi.json -o openapi-production.json
```

In the repository, `openapi.json` at the root is the same file for the commit you have checked out.

## Load it in an API client

In Bruno, Postman or Insomnia, import the URL or the downloaded file. The contract declares one server,
`https://txapela.pilotariak.com`: for local calls, set the base URL of your environment to `http://localhost:8793`,
otherwise your requests go to production.

For the write routes, add the header `Authorization: Bearer <token>` (see
[Set up the organizer token](set-up-the-organizer-token.md)).

## Browse it with Swagger UI

With Docker running, from the root of the repository:

```bash
docker run --rm -p 8080:8080 -e SWAGGER_JSON=/spec/openapi.json -v "$PWD:/spec" swaggerapi/swagger-ui
```

Then open `http://localhost:8080`.

"Try it out" fails against txapela: the Worker answers CORS to the origins of `ALLOWED_ORIGINS` only
(`http://localhost:8081` in development), so the browser refuses the response to a page on another origin. For the same
reason, an online viewer cannot load `http://localhost:8793/api/v1/openapi.json` directly: download the file and open
it instead. `curl` and desktop clients do not apply CORS.

## Regenerate it after a change

The contract is generated from the `#[utoipa::path]` annotations of the handlers. After you change a route, a body or
an error:

```bash
make openapi
```

`cargo test` fails while the committed file differs from the code. On a pull request, the `contract` job of CI runs
`oasdiff breaking` against the base branch, and fails on a breaking change of `/api/v1`.
