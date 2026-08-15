export interface Score {
  total: number;
  recency: number;
  license: number;
  issues: number;
  popularity: number;
  archived_capped: boolean;
}

// Mirrors server's RepositoryAnalysisResponse (analyzer_core::models) --
// returned by both POST /api/repositories/analyze and
// GET /api/repositories/{owner}/{name}.
export interface RepositoryAnalysis {
  github_id: number;
  owner: string;
  name: string;
  full_name: string;
  description: string | null;
  stars: number;
  forks: number;
  open_issues: number;
  subscribers: number;
  language: string | null;
  license: string | null;
  archived: boolean;
  has_issues: boolean;
  url: string;
  default_branch: string;
  topics: string[];
  github_created_at: string;
  github_updated_at: string;
  pushed_at: string;
  readme: string;
  score: Score;
  contribution_assessment: string | null;
  analyzed_at: string;
}

// Mirrors server's RepositorySummaryResponse -- same shape as
// RepositoryAnalysis minus `readme`, returned by GET /api/repositories.
export type RepositorySummary = Omit<RepositoryAnalysis, "readme">;
