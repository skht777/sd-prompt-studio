import { useQuery } from "@tanstack/react-query";
import { healthQueryOptions } from "./hooks/api/health";

export function App() {
  const health = useQuery(healthQueryOptions());

  return (
    <div className="min-h-screen">
      <header className="flex items-center gap-4 border-b border-line bg-s1 px-5 py-3">
        <h1 className="text-sm font-bold">
          sd-<em className="text-accent not-italic">prompt</em>-studio
        </h1>
        <span className="ml-auto text-xs text-muted" data-testid="backend-status">
          backend:{" "}
          {health.isSuccess ? (
            <span className="text-ok">ok (v{health.data.version})</span>
          ) : health.isError ? (
            <span className="text-error">未接続</span>
          ) : (
            "確認中…"
          )}
        </span>
      </header>
      <main className="p-6 text-sm text-muted">
        M1: ハーネス構築済み。ビルダー UI はこれから実装します。
      </main>
    </div>
  );
}
