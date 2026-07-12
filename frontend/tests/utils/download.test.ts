import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { downloadAll, downloadFile, flattenFilename } from "../../src/utils/download";

// jsdom には URL.createObjectURL が無いためテスト内で定義する(clipboard スタブと同じ流儀)
function stubObjectUrl() {
  const createObjectURL = vi.fn(() => "blob:mock");
  const revokeObjectURL = vi.fn();
  Object.defineProperty(URL, "createObjectURL", {
    value: createObjectURL,
    configurable: true,
    writable: true,
  });
  Object.defineProperty(URL, "revokeObjectURL", {
    value: revokeObjectURL,
    configurable: true,
    writable: true,
  });
  return { createObjectURL, revokeObjectURL };
}

describe("download utils", () => {
  let clickSpy: ReturnType<typeof vi.spyOn> | undefined = undefined;

  beforeEach(() => {
    clickSpy = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("flattenFilenameはスラッシュをアンダースコアに置換する", () => {
    expect(flattenFilename("sdps/attire.txt")).toBe("sdps_attire.txt");
    expect(flattenFilename("prompt.txt")).toBe("prompt.txt");
  });

  it("downloadFileはBlob URLを作りアンカーclickで保存して後始末する", () => {
    const { createObjectURL, revokeObjectURL } = stubObjectUrl();
    downloadFile("sdps/attire.txt", "school uniform\n");
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:mock");
  });

  it("downloadAllは全ファイルを逐次ダウンロードする", async () => {
    stubObjectUrl();
    await downloadAll({ "prompt-template.txt": "a", "sdps/attire.txt": "b" }, 0);
    expect(clickSpy).toHaveBeenCalledTimes(2);
  });
});
