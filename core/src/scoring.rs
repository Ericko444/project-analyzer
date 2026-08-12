use crate::models::{RepositorySnapshot, Score};
use chrono::{DateTime, Utc};

const RECENCY_MAX: u8 = 40;
const LICENSE_POINTS: u8 = 15;
const ISSUES_POINTS: u8 = 15;
const POPULARITY_MAX: u8 = 30;
const ARCHIVED_CAP: u8 = 10;

/// Maintenance-health score per the formula resolved in `docs/specs/project-analyzer.md`
/// (Open Questions, Task 6). Pure function of `snapshot` and `now` — no
/// clock reads, no I/O, so identical inputs always produce an identical
/// `Score`.
pub fn score(snapshot: &RepositorySnapshot, now: DateTime<Utc>) -> Score {
    let recency = recency_score(snapshot.pushed_at, now);
    let license = if snapshot.license_present {
        LICENSE_POINTS
    } else {
        0
    };
    let issues = if snapshot.has_issues {
        ISSUES_POINTS
    } else {
        0
    };
    let popularity = popularity_score(snapshot.stars, snapshot.forks, snapshot.subscribers);

    let raw_total = recency + license + issues + popularity;
    let total = if snapshot.archived {
        raw_total.min(ARCHIVED_CAP)
    } else {
        raw_total
    };

    Score {
        total,
        recency,
        license,
        issues,
        popularity,
        archived_capped: snapshot.archived && raw_total > ARCHIVED_CAP,
    }
}

fn recency_score(pushed_at: DateTime<Utc>, now: DateTime<Utc>) -> u8 {
    let days_since_push = (now - pushed_at).num_days().max(0);
    match days_since_push {
        0..=30 => RECENCY_MAX,
        31..=90 => 30,
        91..=180 => 20,
        181..=365 => 10,
        366..=730 => 5,
        _ => 0,
    }
}

fn popularity_score(stars: i64, forks: i64, subscribers: i64) -> u8 {
    let combined = (stars + forks + subscribers).max(0) as f64;
    let scaled = ((combined + 1.0).log10() * 10.0).floor();
    scaled.clamp(0.0, POPULARITY_MAX as f64) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    // Fixed reference point so tests never depend on the system clock.
    fn reference_now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
    }

    fn pushed_days_ago(days: i64) -> DateTime<Utc> {
        reference_now() - Duration::days(days)
    }

    // A repo that would score at (or near) the maximum on every component,
    // so each test case only needs to override the one signal it's testing.
    fn healthy_snapshot() -> RepositorySnapshot {
        RepositorySnapshot {
            pushed_at: pushed_days_ago(1),
            archived: false,
            has_issues: true,
            license_present: true,
            stars: 5_000,
            forks: 500,
            subscribers: 200,
        }
    }

    #[test]
    fn same_input_always_produces_same_output() {
        let snapshot = healthy_snapshot();

        let first = score(&snapshot, reference_now());
        let second = score(&snapshot, reference_now());

        assert_eq!(first, second);
    }

    #[test]
    fn brand_new_repo_gets_full_recency_points() {
        let snapshot = RepositorySnapshot {
            pushed_at: pushed_days_ago(0),
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.recency, 40);
    }

    #[test]
    fn stale_repo_gets_zero_recency_points() {
        let snapshot = RepositorySnapshot {
            pushed_at: pushed_days_ago(1_000),
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.recency, 0);
    }

    #[test]
    fn recency_buckets_are_correct_at_their_edges() {
        let cases = [
            (30, 40),
            (31, 30),
            (90, 30),
            (91, 20),
            (180, 20),
            (181, 10),
            (365, 10),
            (366, 5),
            (730, 5),
            (731, 0),
        ];

        for (days_ago, expected_recency) in cases {
            let snapshot = RepositorySnapshot {
                pushed_at: pushed_days_ago(days_ago),
                ..healthy_snapshot()
            };

            let result = score(&snapshot, reference_now());

            assert_eq!(
                result.recency, expected_recency,
                "expected {days_ago} days ago to score {expected_recency} recency points"
            );
        }
    }

    #[test]
    fn missing_license_scores_zero_license_points() {
        let snapshot = RepositorySnapshot {
            license_present: false,
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.license, 0);
    }

    #[test]
    fn disabled_issue_tracker_scores_zero_issue_points() {
        let snapshot = RepositorySnapshot {
            has_issues: false,
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.issues, 0);
    }

    #[test]
    fn zero_engagement_scores_zero_popularity_points() {
        let snapshot = RepositorySnapshot {
            stars: 0,
            forks: 0,
            subscribers: 0,
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.popularity, 0);
    }

    #[test]
    fn popularity_points_are_capped_even_for_huge_repos() {
        let snapshot = RepositorySnapshot {
            stars: 500_000,
            forks: 50_000,
            subscribers: 10_000,
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.popularity, 30);
    }

    #[test]
    fn archived_repo_is_capped_regardless_of_other_signals() {
        let snapshot = RepositorySnapshot {
            archived: true,
            ..healthy_snapshot()
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.total, 10);
        assert!(result.archived_capped);
    }

    #[test]
    fn archived_repo_with_an_already_low_score_is_not_reported_as_capped() {
        let snapshot = RepositorySnapshot {
            archived: true,
            pushed_at: pushed_days_ago(1_000),
            has_issues: false,
            license_present: false,
            stars: 0,
            forks: 0,
            subscribers: 0,
        };

        let result = score(&snapshot, reference_now());

        assert_eq!(result.total, 0);
        assert!(!result.archived_capped);
    }

    #[test]
    fn healthy_repo_totals_the_sum_of_its_components() {
        let snapshot = healthy_snapshot();

        let result = score(&snapshot, reference_now());

        assert_eq!(
            result.total,
            result.recency + result.license + result.issues + result.popularity
        );
        assert!(!result.archived_capped);
    }
}
