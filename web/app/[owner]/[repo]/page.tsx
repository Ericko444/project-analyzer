import { notFound } from "next/navigation";
import AnalysisResult from "@/components/AnalysisResult";
import { API_BASE_URL } from "@/lib/api";
import type { RepositoryAnalysis } from "@/lib/types";

export default async function RepositoryDetailPage({
  params,
}: PageProps<"/[owner]/[repo]">) {
  const { owner, repo } = await params;

  const response = await fetch(
    `${API_BASE_URL}/api/repositories/${owner}/${repo}`,
    { cache: "no-store" },
  );

  if (response.status === 404) {
    notFound();
  }

  if (!response.ok) {
    throw new Error("Could not load this repository. Is the server running?");
  }

  const result = (await response.json()) as RepositoryAnalysis;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col px-6 py-16">
      <AnalysisResult result={result} />
    </div>
  );
}
