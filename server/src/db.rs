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
