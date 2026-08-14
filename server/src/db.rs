use analyzer_core::{
    scoring, RepositoryAnalysisResponse, RepositorySnapshot, RepositorySummaryResponse,
};
use chrono::{DateTime, Utc};
use sqlx::postgres::{PgPool, PgPoolOptions};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub struct AnalysisRow {
    pub id: Uuid,
    pub github_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub stars: i64,
    pub forks: i64,
    pub open_issues: i64,
    pub subscribers: i64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub has_issues: bool,
    pub url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub github_created_at: DateTime<Utc>,
    pub github_updated_at: DateTime<Utc>,
    pub pushed_at: DateTime<Utc>,
    pub readme: String,
    pub maintenance_score: Option<i16>,
    pub contribution_assessment: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewAnalysis {
    pub github_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub stars: i64,
    pub forks: i64,
    pub open_issues: i64,
    pub subscribers: i64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub has_issues: bool,
    pub url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub github_created_at: DateTime<Utc>,
    pub github_updated_at: DateTime<Utc>,
    pub pushed_at: DateTime<Utc>,
    pub readme: String,
    pub maintenance_score: Option<i16>,
    pub contribution_assessment: Option<String>,
}

pub async fn create_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await
}

/// Plain insert, no upsert. Re-analysis semantics (update vs. version vs.
/// no-op an already-known repo) are a Task 11 decision, not this one.
pub async fn insert_analysis(
    pool: &PgPool,
    input: NewAnalysis,
) -> Result<AnalysisRow, sqlx::Error> {
    sqlx::query_as::<_, AnalysisRow>(
        r#"
        INSERT INTO analyses (
            github_id, owner, name, full_name, description, stars, forks,
            open_issues, subscribers, language, license, archived,
            has_issues, url, default_branch, topics, github_created_at,
            github_updated_at, pushed_at, readme, maintenance_score,
            contribution_assessment
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14,
                $15, $16, $17, $18, $19, $20, $21, $22)
        RETURNING *
        "#,
    )
    .bind(input.github_id)
    .bind(input.owner)
    .bind(input.name)
    .bind(input.full_name)
    .bind(input.description)
    .bind(input.stars)
    .bind(input.forks)
    .bind(input.open_issues)
    .bind(input.subscribers)
    .bind(input.language)
    .bind(input.license)
    .bind(input.archived)
    .bind(input.has_issues)
    .bind(input.url)
    .bind(input.default_branch)
    .bind(input.topics)
    .bind(input.github_created_at)
    .bind(input.github_updated_at)
    .bind(input.pushed_at)
    .bind(input.readme)
    .bind(input.maintenance_score)
    .bind(input.contribution_assessment)
    .fetch_one(pool)
    .await
}

pub async fn get_analysis_by_owner_repo(
    pool: &PgPool,
    owner: &str,
    name: &str,
) -> Result<Option<AnalysisRow>, sqlx::Error> {
    sqlx::query_as::<_, AnalysisRow>("SELECT * FROM analyses WHERE owner = $1 AND name = $2")
        .bind(owner)
        .bind(name)
        .fetch_optional(pool)
        .await
}

pub async fn list_analyses(pool: &PgPool) -> Result<Vec<AnalysisRow>, sqlx::Error> {
    sqlx::query_as::<_, AnalysisRow>("SELECT * FROM analyses ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

/// Maps a persisted row to the `POST /analyze` response shape. `score` isn't
/// read from a stored column -- only `maintenance_score` (the total) is
/// persisted, not the per-component breakdown -- it's re-derived from the
/// row's own raw metadata via `scoring::score`, using `row.created_at` as the
/// scoring clock. That reconstructs a breakdown identical to the one
/// produced the moment this row was first inserted, deterministically, on
/// every call, without a schema change and without "cached" responses
/// drifting as wall-clock time passes (recency stays pinned to when the
/// analysis actually happened, not to whenever it's re-read).
pub fn to_analysis_response(row: AnalysisRow) -> RepositoryAnalysisResponse {
    let snapshot = RepositorySnapshot {
        pushed_at: row.pushed_at,
        archived: row.archived,
        has_issues: row.has_issues,
        license_present: row.license.is_some(),
        stars: row.stars,
        forks: row.forks,
        subscribers: row.subscribers,
    };
    let score = scoring::score(&snapshot, row.created_at);

    RepositoryAnalysisResponse {
        github_id: row.github_id,
        owner: row.owner,
        name: row.name,
        full_name: row.full_name,
        description: row.description,
        stars: row.stars,
        forks: row.forks,
        open_issues: row.open_issues,
        subscribers: row.subscribers,
        language: row.language,
        license: row.license,
        archived: row.archived,
        has_issues: row.has_issues,
        url: row.url,
        default_branch: row.default_branch,
        topics: row.topics,
        github_created_at: row.github_created_at,
        github_updated_at: row.github_updated_at,
        pushed_at: row.pushed_at,
        readme: row.readme,
        score,
        contribution_assessment: row.contribution_assessment,
        analyzed_at: row.created_at,
    }
}

/// Maps a persisted row to the `GET /repositories` feed shape -- same
/// score-recomputation logic as `to_analysis_response`, just without the
/// `readme` field a feed list doesn't need.
pub fn to_summary_response(row: AnalysisRow) -> RepositorySummaryResponse {
    let snapshot = RepositorySnapshot {
        pushed_at: row.pushed_at,
        archived: row.archived,
        has_issues: row.has_issues,
        license_present: row.license.is_some(),
        stars: row.stars,
        forks: row.forks,
        subscribers: row.subscribers,
    };
    let score = scoring::score(&snapshot, row.created_at);

    RepositorySummaryResponse {
        github_id: row.github_id,
        owner: row.owner,
        name: row.name,
        full_name: row.full_name,
        description: row.description,
        stars: row.stars,
        forks: row.forks,
        open_issues: row.open_issues,
        subscribers: row.subscribers,
        language: row.language,
        license: row.license,
        archived: row.archived,
        has_issues: row.has_issues,
        url: row.url,
        default_branch: row.default_branch,
        topics: row.topics,
        github_created_at: row.github_created_at,
        github_updated_at: row.github_updated_at,
        pushed_at: row.pushed_at,
        score,
        contribution_assessment: row.contribution_assessment,
        analyzed_at: row.created_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input(owner: &str, name: &str) -> NewAnalysis {
        let now = Utc::now();
        NewAnalysis {
            github_id: 1,
            owner: owner.to_string(),
            name: name.to_string(),
            full_name: format!("{owner}/{name}"),
            description: Some("A test repo".to_string()),
            stars: 10,
            forks: 2,
            open_issues: 1,
            subscribers: 3,
            language: Some("Rust".to_string()),
            license: Some("MIT".to_string()),
            archived: false,
            has_issues: true,
            url: format!("https://github.com/{owner}/{name}"),
            default_branch: "main".to_string(),
            topics: vec!["rust".to_string()],
            github_created_at: now,
            github_updated_at: now,
            pushed_at: now,
            readme: "# Test".to_string(),
            maintenance_score: None,
            contribution_assessment: None,
        }
    }

    fn sample_row(owner: &str, name: &str) -> AnalysisRow {
        let now = Utc::now();
        AnalysisRow {
            id: Uuid::new_v4(),
            github_id: 1,
            owner: owner.to_string(),
            name: name.to_string(),
            full_name: format!("{owner}/{name}"),
            description: Some("A test repo".to_string()),
            stars: 10,
            forks: 2,
            open_issues: 1,
            subscribers: 3,
            language: Some("Rust".to_string()),
            license: Some("MIT".to_string()),
            archived: false,
            has_issues: true,
            url: format!("https://github.com/{owner}/{name}"),
            default_branch: "main".to_string(),
            topics: vec!["rust".to_string()],
            github_created_at: now,
            github_updated_at: now,
            pushed_at: now,
            readme: "# Test".to_string(),
            maintenance_score: Some(42),
            contribution_assessment: Some("Worth contributing.".to_string()),
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn maps_a_row_to_the_analysis_response() {
        let row = sample_row("octocat", "hello-world");

        let response = to_analysis_response(row);

        assert_eq!(response.owner, "octocat");
        assert_eq!(response.full_name, "octocat/hello-world");
        assert_eq!(
            response.contribution_assessment.as_deref(),
            Some("Worth contributing.")
        );
    }

    #[test]
    fn recomputes_the_score_breakdown_from_raw_metadata() {
        let row = sample_row("octocat", "hello-world");
        let expected = scoring::score(
            &RepositorySnapshot {
                pushed_at: row.pushed_at,
                archived: row.archived,
                has_issues: row.has_issues,
                license_present: row.license.is_some(),
                stars: row.stars,
                forks: row.forks,
                subscribers: row.subscribers,
            },
            row.created_at,
        );

        let response = to_analysis_response(row);

        assert_eq!(response.score, expected);
    }

    #[test]
    fn score_recomputation_is_pinned_to_analyzed_at_not_wall_clock() {
        let mut row = sample_row("octocat", "hello-world");
        // Pushed 100 days before this row was *created* -- the recency
        // bucket should reflect that gap relative to `created_at`, not
        // whenever this test happens to run.
        row.created_at = Utc::now();
        row.pushed_at = row.created_at - chrono::Duration::days(100);

        let response = to_analysis_response(row);

        assert_eq!(response.score.recency, 20); // the 91..=180-day bucket
    }

    #[test]
    fn maps_a_row_to_the_summary_response_without_readme() {
        let row = sample_row("octocat", "hello-world");

        let response = to_summary_response(row);

        assert_eq!(response.owner, "octocat");
        assert_eq!(response.full_name, "octocat/hello-world");
        assert_eq!(
            response.contribution_assessment.as_deref(),
            Some("Worth contributing.")
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn inserts_and_fetches_by_owner_and_name(pool: PgPool) {
        let inserted = insert_analysis(&pool, sample_input("octocat", "hello-world"))
            .await
            .expect("insert should succeed");

        let fetched = get_analysis_by_owner_repo(&pool, "octocat", "hello-world")
            .await
            .expect("query should succeed")
            .expect("row should exist");

        assert_eq!(inserted.id, fetched.id);
        assert_eq!(fetched.full_name, "octocat/hello-world");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_none_for_unknown_repo(pool: PgPool) {
        let fetched = get_analysis_by_owner_repo(&pool, "nobody", "nothing")
            .await
            .expect("query should succeed");

        assert!(fetched.is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn lists_analyses_most_recent_first(pool: PgPool) {
        insert_analysis(&pool, sample_input("owner-a", "repo-a"))
            .await
            .expect("insert should succeed");
        insert_analysis(&pool, sample_input("owner-b", "repo-b"))
            .await
            .expect("insert should succeed");

        let all = list_analyses(&pool).await.expect("list should succeed");

        assert_eq!(all.len(), 2);
        assert_eq!(all[0].full_name, "owner-b/repo-b");
        assert_eq!(all[1].full_name, "owner-a/repo-a");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn empty_database_returns_empty_list(pool: PgPool) {
        let all = list_analyses(&pool).await.expect("list should succeed");

        assert!(all.is_empty());
    }
}
