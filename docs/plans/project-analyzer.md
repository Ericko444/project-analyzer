# Implementation Plan: Project Analyzer

Source spec: [`docs/specs/project-analyzer.md`](../specs/project-analyzer.md)

## Overview

Take the current skeleton (Axum server with a working `/preview` endpoint and
an unwired, broken `fetch_repository` handler) to a full public pipeline: a
visitor submits a GitHub URL, the backend fetches repo data, computes a
deterministic maintenance-health score, generates an LLM contribution-
worthiness narrative, persists the result to Postgres, and a Next.js frontend
displays it plus a public feed. Foundation work (build fix, DB, core
extraction) is horizontal since everything else depends on it; once the
foundation exists, the analyze → score → persist → display pipeline is built
and verified as one vertical slice before rate limiting and frontend polish.

## Architecture Decisions

- **`analyzer-core` stays I/O-free.** Scoring is a pure function of a
  `RepositorySnapshot`-shaped input. This is what makes it unit-testable
  without mocks and keeps "deterministic" actually true.
- **GitHub and LLM calls live behind thin client modules** (`github.rs`,
  `llm.rs`) with trait-based interfaces, so integration tests can mock them
  instead of hitting real APIs in CI.
- **sqlx runtime-checked queries, not `query!` macros** — avoids requiring a
  live `DATABASE_URL` at `cargo build` time, so the repo builds for anyone
  who clones it without Postgres running. Trade-off: schema mismatches are
  caught at runtime/test time, not compile time — mitigated by integration
  tests that exercise every query against a real test DB.
- **Persistence doubles as a cache.** Because GitHub's unauthenticated API
  caps out at 60 req/hr and every submission also costs an LLM call, an
  already-analyzed repo should be served from Postgres rather than
  re-fetched/re-scored by default (exact re-analysis semantics are an open
  question — see below — but the default path must not silently hammer both
  APIs on every duplicate submission).
- **Rate limiting before frontend polish, not after.** The submit endpoint is
  public and unauthenticated from day one, so the abuse guard ships in the
  same phase as the pipeline goes live, not as a later add-on.

## Task List

### Phase 0: Fix the Foundation

- [ ] **Task 1: Fix the `reqwest` build failure**
  - **Description:** `server/Cargo.toml` declares `reqwest = "0.13.4"`
    without the `json` feature, so `Response::json::<T>()` doesn't exist and
    `cargo build` currently fails in `handlers.rs`.
  - **Acceptance criteria:**
    - [ ] `reqwest` dependency includes `features = ["json"]`
    - [ ] `cargo build --workspace` succeeds
  - **Verification:**
    - [ ] `cargo build --workspace`
  - **Dependencies:** None
  - **Files likely touched:** `server/Cargo.toml`
  - **Estimated scope:** XS

- [ ] **Task 2: Wire `fetch_repository` into routes**
  - **Description:** `fetch_repository` is fully implemented in
    `handlers.rs` but `routes.rs` only registers `POST /preview`. Add the
    missing route so the endpoint is actually reachable.
  - **Acceptance criteria:**
    - [ ] `POST /api/repositories/fetch` (or equivalent path) is routed to
      `fetch_repository`
    - [ ] Manual `curl` against a real GitHub URL returns a populated
      `RepositoryFetchResponse`
  - **Verification:**
    - [ ] `cargo build --workspace`
    - [ ] Manual check: `curl -X POST localhost:3000/api/repositories/fetch -d '{"url":"https://github.com/tokio-rs/axum"}'`
  - **Dependencies:** Task 1
  - **Files likely touched:** `server/src/routes.rs`
  - **Estimated scope:** XS

### Checkpoint: Foundation
- [ ] `cargo build --workspace` and `cargo test --workspace` are clean
- [ ] Both `/preview` and `/fetch` work end-to-end against a real repo
- [ ] Review with human before proceeding

### Phase 1: Backend Structure & Database

- [ ] **Task 3: Extract GitHub API calls into `server/src/github.rs`**
  - **Description:** Move the GitHub-calling logic currently inline in
    `fetch_repository` into a dedicated client module with a trait, so
    handlers stay HTTP-shaped and the client can be mocked in tests. Also
    fixes a bug found during Phase 0 verification: for repos where
    `README.md` is a symlink (e.g. `tokio-rs/axum`), fetching the
    `download_url` returns the literal symlink target text (e.g.
    `"axum/README.md"`) instead of content, because
    `raw.githubusercontent.com` doesn't resolve symlinks. Fix: use the
    base64-encoded `content` field already present on the `/readme` API
    response instead of a second request to `download_url`.
  - **Acceptance criteria:**
    - [ ] `github.rs` exposes a client (trait + concrete impl) with methods
      for fetching repo metadata and README
    - [ ] `handlers.rs` calls the client instead of `reqwest` directly
    - [ ] README content comes from decoding the `/readme` response's
      `content` field (base64), not a second fetch to `download_url`
    - [ ] Existing `/fetch` behavior is unchanged (same response shape),
      except the symlink case now returns real content
    - [ ] A test covers a symlinked README returning resolved content
  - **Verification:**
    - [ ] `cargo test --workspace`
    - [ ] Manual check: `/fetch` still returns identical data for a known repo
  - **Dependencies:** Task 2
  - **Files likely touched:** `server/src/github.rs` (new), `server/src/handlers.rs`, `server/src/main.rs`
  - **Estimated scope:** S

- [ ] **Task 4: Add Postgres + sqlx + migrations**
  - **Description:** Add `sqlx` (postgres, runtime-checked queries) as a
    dependency, set up a local dev Postgres (docker-compose), and create the
    first migration for an `analyses` table (repo identity, raw metadata
    needed for scoring, computed score, LLM narrative, timestamps).
  - **Acceptance criteria:**
    - [ ] `docker-compose.yml` (or documented equivalent) brings up a local
      Postgres
    - [ ] `server/migrations/0001_create_analyses.sql` creates the table
    - [ ] `sqlx migrate run` succeeds against the local DB
    - [ ] `.env.example` documents `DATABASE_URL`
  - **Verification:**
    - [ ] `sqlx migrate run --source server/migrations`
    - [ ] Manual check: table exists via `psql \d analyses`
  - **Dependencies:** None (parallel to Task 3)
  - **Files likely touched:** `server/Cargo.toml`, `server/migrations/0001_create_analyses.sql`, `docker-compose.yml`, `.env.example`
  - **Estimated scope:** S

- [ ] **Task 5: Add `db.rs` with pool + queries**
  - **Description:** Connection pool setup on server start, plus
    `insert_analysis`, `get_analysis_by_owner_repo`, and `list_analyses`
    query functions.
  - **Acceptance criteria:**
    - [ ] Server fails fast with a clear error if it can't connect to
      Postgres on startup
    - [ ] `insert_analysis` / `get_analysis_by_owner_repo` / `list_analyses`
      have integration tests against a real test DB
  - **Verification:**
    - [ ] `cargo test -p server` (integration tests hit a real test DB —
      document how to point them at one)
  - **Dependencies:** Task 4
  - **Files likely touched:** `server/src/db.rs` (new), `server/src/main.rs`
  - **Estimated scope:** S

### Checkpoint: Backend Structure & Database
- [ ] `cargo test --workspace` passes, including DB integration tests
- [ ] Server connects to Postgres on startup and fails loudly if it can't
- [ ] Review with human before proceeding

### Phase 2: Deterministic Scoring

- [x] **Task 6: Decide the scoring formula (decision, not code)**
  - **Description:** This is an open question from the spec, not an
    implementation task. Needs a short exchange with you to pick which
    signals feed the maintenance-health score and how they're weighted
    (candidates already available from GitHub metadata: `pushed_at`
    recency, `archived`, `has_issues`/open issue count, license presence,
    stars/forks as secondary signals). Blocks Task 7.
  - **Acceptance criteria:**
    - [x] Signals and weights are written down (in the spec's Open
      Questions section, resolved) before Task 7 starts
  - **Verification:** N/A (decision, not code)
  - **Dependencies:** None
  - **Files likely touched:** `docs/specs/project-analyzer.md` (updated)
  - **Estimated scope:** N/A

- [x] **Task 7: Implement `core/src/scoring.rs`**
  - **Description:** Pure `score(&RepositorySnapshot) -> Score` function per
    the formula decided in Task 6, with table-driven unit tests covering
    edge cases (archived, no license, stale repo, brand-new repo).
  - **Acceptance criteria:**
    - [x] `score()` has no I/O, no async, takes a snapshot struct, returns a
      deterministic `Score`
    - [x] Same input always produces the same output (test asserts this
      directly by calling twice)
    - [x] Edge cases from Task 6's formula are each covered by a test case
  - **Verification:**
    - [x] `cargo test -p analyzer-core`
  - **Dependencies:** Task 6
  - **Files likely touched:** `core/src/scoring.rs` (new), `core/src/models.rs`, `core/src/lib.rs`
  - **Estimated scope:** S

### Checkpoint: Deterministic Scoring
- [x] `cargo test -p analyzer-core` passes with edge-case coverage
- [ ] Review with human before proceeding

### Phase 3: LLM Contribution Assessment

- [ ] **Task 8: Decide the LLM prompt/output contract (decision, not code)**
  - **Description:** Another open decision: what exactly the LLM is asked
    (prompt shape), what it returns (free text vs. structured
    fields — e.g. a short verdict + reasoning), and which model. Blocks
    Task 9.
  - **Acceptance criteria:**
    - [ ] Prompt template and expected output shape are written down
  - **Verification:** N/A (decision, not code)
  - **Dependencies:** None
  - **Files likely touched:** `docs/specs/project-analyzer.md` (updated)
  - **Estimated scope:** N/A

- [ ] **Task 9: Fetch CONTRIBUTING.md alongside README**
  - **Description:** Extend the GitHub client (Task 3) to also fetch
    CONTRIBUTING.md when present, with a defined fallback when it's absent
    (per spec's open question — resolve alongside this task).
  - **Acceptance criteria:**
    - [ ] Client returns `Option<String>` for CONTRIBUTING.md content
    - [ ] Missing file doesn't error the whole fetch
  - **Verification:**
    - [ ] `cargo test -p server` (mocked GitHub client, present/absent cases)
  - **Dependencies:** Task 3
  - **Files likely touched:** `server/src/github.rs`
  - **Estimated scope:** XS

- [ ] **Task 10: Implement `server/src/llm.rs`**
  - **Description:** Claude API client that takes README (+ optional
    CONTRIBUTING.md) and returns the contribution-worthiness narrative per
    Task 8's contract. Behind a trait so it's mockable in tests.
  - **Acceptance criteria:**
    - [ ] Client reads the API key from env, never hardcoded
    - [ ] Returns a typed result matching Task 8's output contract
    - [ ] Errors from the LLM API surface as a typed error, not a panic
  - **Verification:**
    - [ ] `cargo test -p server` (mocked LLM client)
    - [ ] Manual check: real call against one known repo's README
  - **Dependencies:** Task 8
  - **Files likely touched:** `server/src/llm.rs` (new), `.env.example`
  - **Estimated scope:** S

### Checkpoint: LLM Contribution Assessment
- [ ] Mocked tests pass; one manual real-API call verified by hand
- [ ] Review with human before proceeding

### Phase 4: The Analyze Pipeline (Vertical Slice)

- [ ] **Task 11: `POST /api/repositories/analyze` orchestration endpoint**
  - **Description:** The end-to-end path: normalize URL → check DB for an
    existing analysis (serve cached per the caching decision) → else fetch
    from GitHub → score → get LLM narrative → persist → return the full
    record.
  - **Acceptance criteria:**
    - [ ] A new repo URL produces a persisted row and a full response
      (score + narrative + metadata)
    - [ ] A previously-analyzed repo is served from the DB without
      re-hitting GitHub/LLM (per caching decision in Architecture Decisions)
    - [ ] Errors at any stage (bad URL, GitHub 404, LLM failure) return a
      clear `ApiError`, not a panic
  - **Verification:**
    - [ ] `cargo test -p server` (integration test, mocked GitHub+LLM, real
      test DB)
    - [ ] Manual check: submit the same URL twice, confirm second call is
      fast and doesn't call GitHub/LLM again
  - **Dependencies:** Tasks 5, 7, 10
  - **Files likely touched:** `server/src/handlers.rs`, `server/src/routes.rs`
  - **Estimated scope:** M

- [ ] **Task 12: `GET /api/repositories` feed endpoint**
  - **Description:** Lists persisted analyses, most recent first.
  - **Acceptance criteria:**
    - [ ] Returns an array of summary records (enough for a feed list view)
    - [ ] Empty DB returns an empty array, not an error
  - **Verification:**
    - [ ] `cargo test -p server`
  - **Dependencies:** Task 11
  - **Files likely touched:** `server/src/handlers.rs`, `server/src/routes.rs`
  - **Estimated scope:** XS

- [ ] **Task 13: `GET /api/repositories/{owner}/{name}` detail endpoint**
  - **Description:** Returns the full persisted analysis for one repo, or
    404 if never analyzed.
  - **Acceptance criteria:**
    - [ ] Known repo returns full record
    - [ ] Unknown repo returns 404 with a clear error body
  - **Verification:**
    - [ ] `cargo test -p server`
  - **Dependencies:** Task 11
  - **Files likely touched:** `server/src/handlers.rs`, `server/src/routes.rs`
  - **Estimated scope:** XS

### Checkpoint: Analyze Pipeline
- [ ] Full round trip verified by hand: submit a real URL, see it in the
  feed, see it in detail view, resubmit and confirm cache hit
- [ ] Review with human before proceeding

### Phase 5: Rate Limiting

- [ ] **Task 14: Per-IP rate limiting on the analyze endpoint**
  - **Description:** Add `tower_governor` (or equivalent) middleware on
    `POST /api/repositories/analyze` so a single IP can't exhaust the
    GitHub/LLM budget. Exact threshold is an open question — pick a
    conservative default (e.g. a handful of requests per minute) and note it
    as adjustable.
  - **Acceptance criteria:**
    - [ ] Requests beyond the threshold return `429` with a clear body
    - [ ] `/preview`, feed, and detail endpoints remain unaffected (or have
      their own, looser limits — decide during implementation)
  - **Verification:**
    - [ ] `cargo test -p server` (rate limit trips in a test)
    - [ ] Manual check: script N+1 rapid requests, confirm the last one 429s
  - **Dependencies:** Task 11
  - **Files likely touched:** `server/src/main.rs`, `server/Cargo.toml`
  - **Estimated scope:** S

### Checkpoint: Rate Limiting
- [ ] 429 behavior verified manually
- [ ] Review with human before proceeding

### Phase 6: Frontend

- [ ] **Task 15: Scaffold Next.js app in `web/`**
  - **Description:** `create-next-app` with App Router + TypeScript, base
    layout, API base URL configured via env var.
  - **Acceptance criteria:**
    - [ ] `npm run dev` serves a blank app locally
    - [ ] `npm run build` succeeds
  - **Verification:**
    - [ ] `npm run build` in `web/`
  - **Dependencies:** None (can start anytime; needs Task 11-13 to be useful)
  - **Files likely touched:** `web/` (new directory tree)
  - **Estimated scope:** S

- [ ] **Task 16: Submit page**
  - **Description:** Form that posts a GitHub URL to
    `POST /api/repositories/analyze`, shows a loading state, then renders
    the result (or a clear error).
  - **Acceptance criteria:**
    - [ ] Submitting a valid URL shows score + narrative on success
    - [ ] Submitting an invalid URL shows the backend's error message
  - **Verification:**
    - [ ] Manual check in browser against the real running backend
  - **Dependencies:** Tasks 11, 15
  - **Files likely touched:** `web/app/page.tsx` or `web/app/submit/`
  - **Estimated scope:** M

- [ ] **Task 17: Feed page**
  - **Description:** Renders `GET /api/repositories` as a browsable list,
    linking each entry to its detail page.
  - **Acceptance criteria:**
    - [ ] List renders real persisted analyses
    - [ ] Empty state is handled (no analyses yet)
  - **Verification:**
    - [ ] Manual check in browser
  - **Dependencies:** Tasks 12, 15
  - **Files likely touched:** `web/app/feed/page.tsx`
  - **Estimated scope:** M

- [ ] **Task 18: Detail page**
  - **Description:** Renders `GET /api/repositories/{owner}/{name}` — full
    score breakdown + LLM narrative for one repo.
  - **Acceptance criteria:**
    - [ ] Known repo renders full detail
    - [ ] Unknown repo shows a not-found state
  - **Verification:**
    - [ ] Manual check in browser
  - **Dependencies:** Tasks 13, 15
  - **Files likely touched:** `web/app/[owner]/[repo]/page.tsx`
  - **Estimated scope:** M

### Checkpoint: Complete
- [ ] Full click-through in a real browser: submit → see result → visit
  feed → visit detail → resubmit same repo (cache path)
- [ ] `cargo test --workspace` and `npm run build` both clean
- [ ] All spec Success Criteria met
- [ ] Ready for review

## Risks and Mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| GitHub unauthenticated rate limit (60 req/hr) throttles the public demo | High | Persistence acts as a cache (Architecture Decisions); consider `GITHUB_TOKEN` support as a fast-follow, not blocking v1 |
| Public, unauthenticated submit endpoint drives up LLM API cost | Med | Rate limiting ships in the same phase as the pipeline (Phase 5, right after Phase 4) |
| sqlx runtime-checked queries lose compile-time schema safety | Low-Med | Integration tests exercise every query against a real test DB (Task 5) |
| Scoring formula bikeshedding stalls Phase 2 | Med | Task 6 is scoped as a quick decision, not a research project — ship a simple v1 formula, iterate later |
| Rate limiting by IP alone is bypassable (VPN/IP rotation) | Low | Accepted for v1 per the spec's constraint (auth comes later); not a blocker |

## Open Questions

- Scoring formula/weights — resolved in Task 6, before Phase 2 starts.
- LLM prompt/output contract — resolved in Task 8, before Phase 3 finishes.
- Rate limit threshold — a conservative default is chosen during Task 14;
  revisit once there's real traffic data.
- Re-analysis/caching semantics — default is "serve cached, no re-fetch,"
  decided as part of Task 11; revisit if a "force refresh" need shows up.
- Deployment targets (Postgres host, backend host, frontend host) — not
  needed until the Checkpoint: Complete stage; can be decided later without
  blocking any task above.
