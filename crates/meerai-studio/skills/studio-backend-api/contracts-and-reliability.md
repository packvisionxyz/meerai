# Backend API Contracts, Pagination, and Reliability Checklist

Reference rules for HTTP API design, safe migrations, concurrency, logging, and integration testing across Rust, Go, TypeScript/Bun, and Python/`uv`.

## 1. Error Envelope and HTTP Status Mapping

Return one consistent JSON envelope on every non-2xx response:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "Email must be valid.",
    "details": { "email": "invalid format" },
    "request_id": "req_01j..."
  }
}
```

| Status | When to Return |
| --- | --- |
| `200` / `201` / `204` | Read/update success, resource created (include `Location` or entity), delete/no-body success |
| `400` / `422` | Malformed syntax vs syntactically valid payload failing field/domain validation |
| `401` | Missing, expired, or invalid authentication credential |
| `403` | Authenticated caller lacks permission for this action or resource |
| `404` | Resource missing (also used when hiding existence across tenants) |
| `409` | Unique constraint violation, stale ETag/SHA version conflict, or duplicate state transition |
| `429` | Rate limit or quota exceeded (include `Retry-After`) |
| `500` / `503` | Unexpected internal error (generic message only) vs temporary dependency unavailability |

## 2. Cursor Pagination and Filtering

- Prefer opaque **keyset/cursor pagination** (`?limit=50&cursor=...`, returning `items` and `next_cursor`) over unbounded lists or deep `OFFSET` scans.
- Always clamp `limit` server-side (default `20–50`, hard max `100–200`) and include a unique tie-breaker column (for example `(created_at DESC, id DESC)`) so pages never skip or duplicate rows.
- Allowlist sort fields and filter operators explicitly; never pass raw query keys into SQL identifiers.

## 3. Migration and Concurrency Safety

- Lock optimistic updates with a version column, `updated_at`, or content SHA (`409 Conflict` on mismatch).
- Use unique database constraints plus transactional upserts instead of check-then-insert races.
- Never run destructive migrations (`DROP COLUMN`, type narrowing, `NOT NULL` without default) inside the same deploy that stops reading old fields.
- Validate foreign-key cascades, index bloat, and backup/restore steps on a disposable copy.

## 4. Outbound Calls, Timeouts, and Logging

- Set explicit connect, read, and total timeouts on every HTTP, DB, and queue call.
- Retry only idempotent operations with bounded exponential backoff + jitter; respect `429 Retry-After` and fail fast when a downstream circuit opens.
- Emit structured JSON logs carrying `request_id`, route template, status, latency ms, and safe error code. Redact `Authorization`, cookies, API keys, passwords, emails, and full request bodies by default.

## 5. Minimum Integration Test Matrix

| Scenario | Assertion |
| --- | --- |
| Happy path CRUD | Expected `200`/`201`/`204`, schema matches contract, persisted on re-read |
| Validation failure | `400`/`422` with structured `error.details`, zero partial writes |
| Missing / expired auth | `401`, no data leaked |
| Wrong role / other tenant | `403` or `404`, target record untouched |
| Missing resource | `404` structured envelope |
| Version/unique conflict | `409`, existing row preserved |
| Duplicate `Idempotency-Key` | Returns original outcome once with zero duplicate side effects |
| Health probes | `/health` returns `200`; `/ready` fails `503` when DB/dependency is unavailable |
