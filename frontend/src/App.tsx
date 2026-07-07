import { useQuery } from "@tanstack/react-query";
import { healthQueryOptions } from "./hooks/api/health";
import BuilderPage from "./pages/BuilderPage";

export function App() {
  const health = useQuery(healthQueryOptions());

  return (
    <div className="flex h-screen flex-col">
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
      <BuilderPage />
    </div>
  );
}
