# Spec: Project Analyzer

Source intent: [`docs/intent/project-analyzer.md`](../intent/project-analyzer.md)

## Objective

A public tool that scores GitHub repositories on two axes and persists the
result:

1. **Maintenance health** — deterministic, computed from GitHub metadata
   (`pushed_at` recency, issue/PR activity, release cadence, archived status,
   license presence, etc.). Same inputs must always produce the same score —
   no LLM involvement in this path.
2. **Worth contributing to** — an LLM-written narrative judgment, built by
   reading the repo's README and (where present) CONTRIBUTING.md, assessing
   onboarding friction and contributor-friendliness.

A visitor pastes a GitHub URL, the backend fetches + scores + persists it to
Postgres, and the Next.js frontend shows the result plus a public feed of all
previously analyzed repos. No accounts; the only user-facing input is the URL
submission, rate-limited per IP.

**Users:** the repo owner (personal repo-vetting tool) and portfolio
visitors/recruiters (public demo, no login).

## Tech Stack

- **Backend:** Rust, Axum 0.8, Tokio, workspace of two crates:
  - `analyzer-core` — pure domain logic (models, deterministic scoring). No
    I/O, no framework dependencies.
  - `server` — Axum HTTP layer: routes, handlers, GitHub client, LLM client,
    DB access.
- **Database:** Postgres, accessed via `sqlx` (runtime-checked queries, not
  the `query!` compile-time macros — see Boundaries), with `sqlx migrate` for
  schema changes.
- **LLM:** Anthropic Claude API, for the contribution-worthiness narrative
  only. Never used in the deterministic scoring path.
- **Frontend:** Next.js (App Router, TypeScript), new `web/` directory at
  repo root — submit form, single-analysis view, public feed.
- **Rate limiting:** per-IP, in-process (e.g. `tower_governor`), no external
  store.

## Commands

**Backend** (from repo root):
```
Build:      cargo build --workspace
Test:       cargo test --workspace
Run server: cargo run -p server
Lint:       cargo clippy --workspace --all-targets -- -D warnings
Format:     cargo fmt --all -- --check
Migrate:    sqlx migrate run --source server/migrations
```

**Frontend** (from `web/`, once scaffolded):
```
Dev:    npm run dev
Build:  npm run build
Lint:   npm run lint
```

## Project Structure

```
core/               → analyzer-core crate: models + deterministic scoring (pure, no I/O)
  src/models.rs      → shared request/response/domain types
  src/scoring.rs      → maintenance-health scoring logic (new)
  src/lib.rs
server/             → axum HTTP server
  src/handlers.rs    → route handlers
  src/routes.rs      → route wiring
  src/github.rs       → GitHub API client (new — extracted from handlers.rs)
  src/llm.rs          → Claude API client for contribution assessment (new)
  src/db.rs           → sqlx pool + queries (new)
  src/main.rs
  migrations/         → sqlx migrations (new)
web/                → Next.js frontend (new, to be scaffolded)
  app/                → App Router pages: submit, feed, [owner]/[repo] detail
docs/
  intent/             → confirmed intent docs (this feature's source of truth for "why")
  specs/              → this spec and future feature specs
  plans/              → implementation plans (task breakdowns per phase)
  technical-notes/    → one doc per phase, written after each task completes
                         (see Documentation Convention below)
```

## Code Style

Existing style, established in `server/src/handlers.rs` — keep matching it:

```rust
type ApiError = (StatusCode, Json<ErrorResponse>);

pub async fn some_handler(
    Json(payload): Json<SomeRequest>,
) -> Result<Json<SomeResponse>, ApiError> {
    let thing = do_something(&payload)
        .map_err(|_| bad_request("Specific, user-facing message"))?;
    Ok(Json(SomeResponse { .. }))
}

fn bad_request(message: &str) -> ApiError {
    (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: message.to_string() }))
}
```

- Handlers return `Result<Json<T>, ApiError>`; never `.unwrap()` on request-
  path fallible calls.
- Error constructors (`bad_request`, `external_service_error`, ...) are small
  free functions, one per status code family.
- `analyzer_core` types are the DTOs; handlers convert GitHub's wire shapes
  into them, never leak GitHub's raw JSON shape past the handler boundary.
- Scoring functions in `core` are pure: `fn score(&RepositorySnapshot) -> Score`,
  no async, no network, fully unit-testable without mocks.

## Testing Strategy

- **`analyzer-core`:** `cargo test -p analyzer-core`. Table-driven unit tests
  for scoring — fixed input snapshots → expected score, covering edge cases
  (archived repo, no license, no commits in N years, brand-new repo).
- **`server`:** `cargo test -p server`. Integration tests against real routes
  (e.g. via `axum::body` + `tower::ServiceExt::oneshot`) with GitHub/LLM calls
  mocked at the client boundary (`github.rs` / `llm.rs` behind a trait), and a
  test Postgres database (local or `testcontainers`) for persistence tests.
- **Frontend:** not blocking v1; add basic component/e2e coverage once the
  pages exist. Not specified further here — revisit in a follow-up spec if
  the frontend grows non-trivial logic.
- No LLM calls in unit/CI tests — the LLM client is mocked; a manual/optional
  test path hits the real API.

## Documentation Convention

After finishing each task from `docs/plans/project-analyzer.md`, add a
technical-approach write-up to `docs/technical-notes/<phase-name>.md` (one
file per phase, appended to as its tasks complete) covering what was built
and *why* — the Rust- and large-scale-project-specific reasoning behind each
decision, not a restatement of the diff.

Audience: someone comfortable with Rust fundamentals (ownership, `Result`,
traits, basic async) but new to structuring a large, multi-crate project.
Explain things like: why a crate feature flag mattered, why an error type
was shaped the way it was, why a module boundary was drawn where it was, why
a test was structured to avoid needing mocks/a live service, why a schema or
API choice trades off one thing for another. Skip explaining basic Rust
syntax; don't skip explaining *why this is a reasonable way to build
something at this scale*.

## Boundaries

- **Always:**
  - Run `cargo build --workspace`, `cargo test --workspace`, and
    `cargo clippy` clean before committing.
  - Keep `analyzer-core` free of I/O and framework dependencies — scoring
    stays pure and deterministic.
  - Add a migration for every schema change; never hand-edit the DB.
  - Validate/normalize GitHub URLs before making any external call.
  - Keep the rate limiter active on any public submission endpoint.
- **Ask first:**
  - Changing the LLM provider or model.
  - Adding new external crate dependencies.
  - Deployment/hosting provider choice.
  - Changing a public API response shape once the frontend depends on it.
  - Deciding whether re-analyzing an already-known repo overwrites or
    versions the existing record.
- **Never:**
  - Commit `.env` files, API keys, or DB credentials.
  - Commit `target/`, `node_modules/`, or `.next/`.
  - Use sqlx's compile-time `query!` macros (they require a live
    `DATABASE_URL` at build time — breaks builds for anyone who clones the
    repo without a DB running).
  - Ship the public submit endpoint without rate limiting.

## Success Criteria

1. `cargo build --workspace` and `cargo test --workspace` succeed with no
   errors (fixes the current `reqwest` `json`-feature build failure).
2. `fetch_repository` is reachable via a routed endpoint (fixes the current
   unwired handler).
3. Given a repo snapshot, the maintenance-health score is a pure function of
   that snapshot — calling it twice on identical input yields an identical
   score.
4. The contribution-worthiness LLM narrative is generated from the repo's
   README (+ CONTRIBUTING.md when present) and stored alongside the score.
5. Submitting a GitHub URL persists one row per analyzed repo in Postgres via
   a tracked migration.
6. A feed endpoint/page lists previously analyzed repos; a detail
   endpoint/page shows one repo's full analysis.
7. The public submit path is rate-limited per IP and returns `429` once the
   limit is exceeded.
8. The Next.js frontend (`web/`) renders: submit form, feed, detail view,
   each backed by the real API (no mock data).

## Open Questions

- ~~Exact scoring formula/weights for maintenance health~~ — resolved
  (Task 6, 2026-08-12). Recency-dominant, 0-100 total, four additive
  components plus one override:
  - **Recency (0-40):** bucketed by days since `pushed_at` relative to the
    analysis time: `<=30d`=40, `<=90d`=30, `<=180d`=20, `<=365d`=10,
    `<=730d`=5, `>730d`=0.
  - **License (0 or 15):** 15 if a license is present, 0 otherwise.
  - **Issues enabled (0 or 15):** 15 if `has_issues` is true, 0 otherwise.
    (Open issue *count* isn't used — without a closed-issue count to compare
    against, a raw count conflates popularity with neglect.)
  - **Popularity (0-30):** `min(30, floor(log10(stars + forks + subscribers
    + 1) * 10))` — log-scaled so a handful of large repos don't blow the
    curve for everything else.
  - **Archived override:** if `archived` is true, the total is capped at 10
    regardless of the components above — an archived repo isn't
    "maintained" no matter how recently it was pushed to before archiving.
- Rate limit thresholds (requests per IP per time window) — not yet chosen.
- Deployment targets for Postgres, the Rust backend, and the Next.js
  frontend — not yet chosen.
- Re-analysis behavior: does submitting an already-known repo update the
  existing record, version it, or no-op? (Listed under "ask first" above
  until decided.)
- CONTRIBUTING.md fetch strategy: exact path(s)/casing to try, and fallback
  behavior when absent.
