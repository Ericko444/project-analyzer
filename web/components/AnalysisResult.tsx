import type { RepositoryAnalysis } from "@/lib/types";

export default function AnalysisResult({ result }: { result: RepositoryAnalysis }) {
  return (
    <div className="mt-10 rounded border border-black/10 p-6 dark:border-white/15">
      <div className="flex items-baseline justify-between gap-4">
        <a
          href={result.url}
          target="_blank"
          rel="noopener noreferrer"
          className="text-lg font-semibold hover:underline"
        >
          {result.full_name}
        </a>
        <span className="whitespace-nowrap text-2xl font-bold">
          {result.score.total}
          <span className="text-sm font-normal text-zinc-500">/100</span>
        </span>
      </div>

      {result.description && (
        <p className="mt-1 text-sm text-zinc-600 dark:text-zinc-400">{result.description}</p>
      )}

      <dl className="mt-4 grid grid-cols-2 gap-x-6 gap-y-2 text-sm sm:grid-cols-4">
        <ScoreStat label="Recency" value={result.score.recency} max={40} />
        <ScoreStat label="License" value={result.score.license} max={15} />
        <ScoreStat label="Issues" value={result.score.issues} max={15} />
        <ScoreStat label="Popularity" value={result.score.popularity} max={30} />
      </dl>

      {result.score.archived_capped && (
        <p className="mt-3 text-xs text-amber-600 dark:text-amber-400">
          Archived — score capped at 10 regardless of the components above.
        </p>
      )}

      {result.contribution_assessment && (
        <div className="mt-6">
          <h2 className="text-sm font-semibold">Worth contributing to?</h2>
          <p className="mt-1 whitespace-pre-line text-sm text-zinc-700 dark:text-zinc-300">
            {result.contribution_assessment}
          </p>
        </div>
      )}
    </div>
  );
}

function ScoreStat({ label, value, max }: { label: string; value: number; max: number }) {
  return (
    <div>
      <dt className="text-zinc-500">{label}</dt>
      <dd className="font-medium">
        {value}/{max}
      </dd>
    </div>
  );
}
