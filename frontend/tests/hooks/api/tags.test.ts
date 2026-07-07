import { QueryClient } from "@tanstack/react-query";
import { describe, it, expect, vi } from "vitest";
import { tagSearchOptions } from "../../../src/hooks/api/tags";

describe("tagSearchOptions", () => {
  it("クエリとaxisをURLに載せて取得する", async () => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: () => Promise.resolve([{ name: "smile" }]),
    });
    vi.stubGlobal("fetch", fetchMock);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    const data = await client.fetchQuery(tagSearchOptions("笑顔", "expression"));

    expect(data[0].name).toBe("smile");
    const url = String(fetchMock.mock.calls[0][0]);
    expect(url).toContain("/api/tags/search?");
    expect(url).toContain(`q=${encodeURIComponent("笑顔")}`);
    expect(url).toContain("axis=expression");
  });

  it("空クエリではenabledがfalseになる", () => {
    expect(tagSearchOptions("  ", null).enabled).toBe(false);
  });
});
