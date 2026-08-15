import Link from "next/link";
import { API_BASE_URL } from "@/lib/api";
import type { RepositorySummary } from "@/lib/types";

export default async function FeedPage() {
  const response = await fetch(`${API_BASE_URL}/api/repositories`, {
    cache: "no-store",
  });

  if (!response.ok) {
    throw new Error("Could not load the feed. Is the server running?");
  }

  const repositories = (await response.json()) as RepositorySummary[];

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col px-6 py-16">
      <h1 className="text-2xl font-semibold">Feed</h1>
      <p className="mt-2 text-zinc-600 dark:text-zinc-400">
        Every repository analyzed so far, most recent first.
      </p>

      {repositories.length === 0 ? (
        <p className="mt-10 text-sm text-zinc-500">
          No repositories analyzed yet.{" "}
          <Link href="/" className="underline">
            Analyze one
          </Link>
          .
        </p>
      ) : (
        <ul className="mt-8 divide-y divide-black/10 dark:divide-white/10">
          {repositories.map((repo) => (
            <li key={repo.github_id} className="py-4">
              <Link
                href={`/${repo.owner}/${repo.name}`}
                className="flex items-baseline justify-between gap-4 hover:underline"
              >
                <span className="font-medium">{repo.full_name}</span>
                <span className="whitespace-nowrap text-sm font-semibold">
                  {repo.score.total}
                  <span className="font-normal text-zinc-500">/100</span>
                </span>
              </Link>
              {repo.description && (
                <p className="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                  {repo.description}
                </p>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
