# Phase 2: Deterministic Scoring — Technical Notes

Written for: you know Rust's basics but this is your first large, multi-crate
project. These notes explain the *why* behind each change, not just the diff.

## Task 6: Choosing the formula before writing any code

The spec flagged the scoring formula as an open question on purpose — it's a
product decision (which signals matter, how much) dressed up as an
engineering one, and those are cheap to get wrong in a doc and expensive to
get wrong in code with tests already built around it. So this task produced
no code: just a resolved formula written into `docs/specs/project-analyzer.md`
before `scoring.rs` existed. The chosen shape is "recency-dominant" — 40 of
100 points from how recently the repo was pushed to, 15 for license presence,
15 for having issues enabled, 30 for a log-scaled popularity signal, with an
`archived` flag capping the total at 10 regardless of the other four. Writing
the formula down *first* also gave the unit tests in Task 7 a fixed target to
write table rows against, instead of discovering the edge cases while coding.

## Task 7: `core/src/scoring.rs`

**Why `score` takes `now` as a parameter instead of calling `Utc::now()`
internally.** The architecture decision says `analyzer-core` is "I/O-free"
and scoring is "a pure function of a snapshot." Reading the system clock
isn't I/O in the disk/network sense, but it's the same category of problem:
it's a hidden input. Two calls to `score(&snapshot)` five minutes apart could
land in different recency buckets near a boundary, which breaks "same input,
same output" in spirit even if the struct fields didn't change. Making `now:
DateTime<Utc>` an explicit second argument turns "current time" into
*data* the caller supplies, the same way `snapshot` is data. That's what lets
the test suite use a fixed `reference_now()` instead of being flaky near
bucket edges, and it's what makes the "call twice, same output" test in
`same_input_always_produces_same_output` actually prove something.

**Why `RepositorySnapshot` isn't `GitHubRepositoryResponse`.** The GitHub
client's response type carries GitHub's wire shape: `pushed_at` as a raw ISO
string, a `license: Option<GitHubLicense>` struct, fields scoring doesn't
touch (`description`, `topics`, `default_branch`, ...). `RepositorySnapshot`
is narrower on purpose — a `DateTime<Utc>` for `pushed_at`, a plain
`license_present: bool` instead of the license struct — so `scoring.rs` never
has to know GitHub's JSON shape exists. The conversion from one to the other
(parsing the date string, checking `license.is_some()`) belongs in the
`server` crate, at the boundary where GitHub's response first arrives. This
is the same "handlers convert wire shapes into DTOs, core never sees the wire
shape" rule the spec already established for `RepositoryFetchResponse` —
applied one layer deeper.

**Why `Score` carries a breakdown, not just a `total: u8`.** A single number
is fine for storage but useless for explaining *why* a repo scored an 62 —
which matters for a tool whose whole point is "should I contribute here."
Keeping `recency`, `license`, `issues`, `popularity`, and `archived_capped`
as separate fields on `Score` costs nothing at the type level and means the
detail page (Phase 6) can show a breakdown without recomputing anything.

**Why popularity is log-scaled instead of linear.** Stars/forks/subscribers
span several orders of magnitude across real repos — a healthy, actively
maintained library might have 200 stars, a framework might have 90,000. A
linear scale (`stars / 1000`, say) would make almost every repo except the
handful of mega-projects score near zero on this axis, which defeats the
point of it being a *secondary* signal. `log10(combined + 1) * 10`, clamped
to the 30-point max, means going from 10 to 100 combined stars moves the
needle about as much as going from 1,000 to 10,000 — each order of magnitude
is worth roughly the same number of points.

**Why open issue *count* isn't a signal, even though it's available.** A
high open-issue count is ambiguous on its own: it could mean "abandoned, no
one triages issues" or "popular enough that issues pile up faster than they
close." Without a closed-issue count to compute a ratio against (not
available from the `/repos/{owner}/{repo}` endpoint used here), a raw count
would just reward unpopular repos and penalize popular ones for the wrong
reason. `has_issues` (whether the tracker is enabled at all) is a cleaner,
unambiguous proxy for "this maintainer accepts community input" — worth
keeping, worth not overinterpreting.

**Why the archived check is a post-hoc cap, not an early return.** An
earlier draft considered short-circuiting to `Score::default()` (all zeros)
when `archived` is true. The cap-at-10 approach instead still computes every
component normally, then clamps `total`, and separately reports whether the
cap actually changed anything (`archived_capped`). This means an archived
repo that was already going to score near zero (stale, no license, no
issues) isn't misleadingly flagged as "capped" — the
`archived_repo_with_an_already_low_score_is_not_reported_as_capped` test
exists specifically to pin that distinction down.

**Why the tests build one `healthy_snapshot()` and override one field per
case.** Table-driven tests (the recency-bucket-edges test is the clearest
example — ten `(days_ago, expected_recency)` pairs in one array) are good
for enumerating many inputs against one behavior. But most of the edge cases
here (no license, issues disabled, archived) are about isolating a *single*
signal, not sweeping a range. Starting from one "everything scores well"
baseline and using struct-update syntax (`RepositorySnapshot { archived:
true, ..healthy_snapshot() }`) to flip one field means each test's intent is
obvious from its one changed line, and a new signal added to the struct
later won't silently invalidate every existing test — only the `healthy_snapshot()`
constructor needs updating, one place.
