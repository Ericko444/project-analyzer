import Link from "next/link";

export default function RepositoryNotFound() {
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col px-6 py-16">
      <h1 className="text-2xl font-semibold">Not analyzed yet</h1>
      <p className="mt-2 text-zinc-600 dark:text-zinc-400">
        This repository hasn&apos;t been analyzed.{" "}
        <Link href="/" className="underline">
          Analyze it
        </Link>
        , or browse the{" "}
        <Link href="/feed" className="underline">
          feed
        </Link>
        .
      </p>
    </div>
  );
}
