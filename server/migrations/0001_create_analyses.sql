CREATE TABLE analyses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),

    -- GitHub repo identity
    github_id BIGINT NOT NULL,
    owner TEXT NOT NULL,
    name TEXT NOT NULL,
    full_name TEXT NOT NULL,

    -- Raw GitHub metadata (inputs to the deterministic score)
    description TEXT,
    stars BIGINT NOT NULL,
    forks BIGINT NOT NULL,
    open_issues BIGINT NOT NULL,
    subscribers BIGINT NOT NULL,
    language TEXT,
    license TEXT,
    archived BOOLEAN NOT NULL,
    has_issues BOOLEAN NOT NULL,
    url TEXT NOT NULL,
    default_branch TEXT NOT NULL,
    topics TEXT[] NOT NULL DEFAULT '{}',
    github_created_at TIMESTAMPTZ NOT NULL,
    github_updated_at TIMESTAMPTZ NOT NULL,
    pushed_at TIMESTAMPTZ NOT NULL,
    readme TEXT NOT NULL DEFAULT '',

    -- Computed results (nullable: formula/prompt not decided yet, see
    -- docs/plans/project-analyzer.md Tasks 6 and 8)
    maintenance_score SMALLINT,
    contribution_assessment TEXT,

    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    UNIQUE (owner, name)
);

CREATE INDEX idx_analyses_created_at ON analyses (created_at DESC);
