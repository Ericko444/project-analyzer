"use client";

import { useState, type FormEvent } from "react";
import AnalysisResult from "@/components/AnalysisResult";
import type { RepositoryAnalysis } from "@/lib/types";

type SubmitState =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "success"; result: RepositoryAnalysis }
  | { status: "error"; message: string };

export default function Home() {
  const [url, setUrl] = useState("");
  const [state, setState] = useState<SubmitState>({ status: "idle" });

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setState({ status: "loading" });

    let response: Response;
    try {
      response = await fetch("/api/repositories/analyze", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ url }),
      });
    } catch {
      setState({ status: "error", message: "Could not reach the server. Is it running?" });
      return;
    }

    const body = await response.json();

    if (!response.ok) {
      setState({ status: "error", message: body.error ?? "Something went wrong." });
      return;
    }

    setState({ status: "success", result: body as RepositoryAnalysis });
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col px-6 py-16">
      <h1 className="text-2xl font-semibold">Project Analyzer</h1>
      <p className="mt-2 text-zinc-600 dark:text-zinc-400">
        Paste a GitHub repository URL to score its maintenance health and
        contribution-worthiness.
      </p>

      <form onSubmit={handleSubmit} className="mt-8 flex gap-3">
        <input
          type="url"
          required
          value={url}
          onChange={(event) => setUrl(event.target.value)}
          placeholder="https://github.com/owner/repo"
          className="flex-1 rounded border border-black/10 bg-transparent px-3 py-2 text-sm outline-none focus:border-black/30 dark:border-white/15 dark:focus:border-white/30"
        />
        <button
          type="submit"
          disabled={state.status === "loading"}
          className="rounded bg-foreground px-4 py-2 text-sm font-medium text-background disabled:opacity-50"
        >
          {state.status === "loading" ? "Analyzing…" : "Analyze"}
        </button>
      </form>

      {state.status === "error" && (
        <p className="mt-6 text-sm text-red-600 dark:text-red-400">{state.message}</p>
      )}

      {state.status === "success" && <AnalysisResult result={state.result} />}
    </div>
  );
}
