# Studio Backend, API, and Data Engineering

Build reliable, secure, testable HTTP/RPC APIs and persistence layers across Rust, Go, TypeScript/Bun, or Python/`uv`. Use `studio-frontend-web` for client UI architecture and browser checks.

## 1. Contract-First APIs and Layering

- Define shared request, response, error, and pagination schemas in `assets/contracts/` (OpenAPI or JSON Schema) or `packages/shared/` before implementing endpoints.
- Keep three clean layers: **transport** (routing, auth extraction, input parsing, status mapping) -> **domain/service** (business rules, authorization checks, transaction boundaries) -> **repository** (SQL/storage queries, migrations).
- Expose consistent `just` entry points (`just dev`, `just test`, `just build`, `just check`) regardless of language so Studio workers and CI run identical commands.

## 2. Database Migrations and Persistence

- Use **expand-contract** migrations for live schemas: add nullable/new columns -> dual-write/backfill -> switch reads -> drop old columns in a later release.
- Test migrations forward (and rollback where supported) against a **disposable copy** with realistic row shapes.
- Parameterize every query (zero string-concatenated SQL), wrap multi-row invariants in explicit transactions, and add indexes matching real filter/sort columns.

## 3. Security, Reliability, and Observability

- Fail closed on auth and authorization: verify session/token identity and resource ownership on **every** endpoint inside the service layer. Enforce CORS allowlists, CSRF protection for cookie sessions, and rate limits on auth and write routes.
- Accept idempotency keys on non-idempotent mutations (payments, job triggers, creation retries).
- Return one structured error envelope (`code`, `message`, `details`, `request_id`) without leaking stack traces, SQL text, or secrets.
- Provide `GET /health` (liveness) and `GET /ready` (dependency readiness), log structured JSON with correlation/request IDs (redacting tokens/passwords/PII), and set explicit timeouts on every outbound call.

Load [contracts-and-reliability.md](contracts-and-reliability.md) for status codes, pagination rules, concurrency/retry guards, and integration test matrices.

## Verification

1. Run static checks, unit tests, and build (`just check && just test && just build`).
2. Run integration tests exercising real HTTP handlers and a disposable database across happy path, validation errors, auth/authz denials, conflicts, and duplicate idempotency keys.
3. Verify `/health` and `/ready` responses, schema/contract match with frontend consumers, and zero secrets in logs or tracked files. Report measured results and untested external dependencies.

## References

- [contracts-and-reliability.md](contracts-and-reliability.md) — error envelopes, HTTP status mapping, cursor pagination, migration safety, outbound resilience, and integration test matrix.
