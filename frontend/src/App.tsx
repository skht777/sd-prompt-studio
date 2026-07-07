import { useQuery } from "@tanstack/react-query";
import { TagCatalog } from "./components/TagCatalog";
import { healthQueryOptions } from "./hooks/api/health";
import { useSlotStore } from "./stores/slotStore";
import { routeTag } from "./utils/slotRouting";

export function App() {
  const health = useQuery(healthQueryOptions());
  const addTag = useSlotStore((s) => s.addTag);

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
      <div className="grid min-h-0 flex-1 grid-cols-[290px_1fr]">
        <TagCatalog onSelect={(hit) => addTag(routeTag(hit), hit.name)} />
        <main className="p-6 text-sm text-muted">
          スロットボードは M1c で実装します。左のカタログからタグを検索できます。
        </main>
      </div>
    </div>
  );
}
