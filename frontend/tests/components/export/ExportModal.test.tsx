import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ExportModal } from "../../../src/components/export/ExportModal";
import { downloadAll, downloadFile } from "../../../src/utils/download";

vi.mock("../../../src/utils/download", () => ({
  downloadFile: vi.fn(),
  downloadAll: vi.fn().mockResolvedValue(undefined),
}));

const WILDCARD_RESULT = {
  files: {
    "prompt-template.txt": "__sdps/attire__, masterpiece\n",
    "sdps/attire.txt": "school uniform\n",
  },
  notes: ["ネガティブは wildcard 出力に含まれません。text 形式を使ってください"],
};

const TEXT_RESULT = {
  files: { "prompt.txt": "smile, masterpiece\n\nNegative prompt: lowres\n" },
  notes: [],
};

describe("ExportModal", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("ファイル一覧とnotesを表示する", () => {
    render(<ExportModal result={WILDCARD_RESULT} format="wildcard" onClose={() => {}} />);
    expect(screen.getByRole("dialog", { name: "エクスポート結果" })).toBeInTheDocument();
    expect(screen.getByText("prompt-template.txt")).toBeInTheDocument();
    expect(screen.getByText("sdps/attire.txt")).toBeInTheDocument();
    expect(screen.getByText(/text 形式を使ってください/u)).toBeInTheDocument();
  });

  it("個別保存ボタンがdownloadFileを呼ぶ", () => {
    render(<ExportModal result={WILDCARD_RESULT} format="wildcard" onClose={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "sdps/attire.txt を保存" }));
    expect(downloadFile).toHaveBeenCalledWith("sdps/attire.txt", "school uniform\n");
  });

  it("複数ファイルのとき「すべて保存」がdownloadAllを呼ぶ", () => {
    render(<ExportModal result={WILDCARD_RESULT} format="wildcard" onClose={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "すべて保存" }));
    expect(downloadAll).toHaveBeenCalledWith(WILDCARD_RESULT.files);
  });

  it("単一ファイルのとき「すべて保存」を出さない", () => {
    render(<ExportModal result={TEXT_RESULT} format="text" onClose={() => {}} />);
    expect(screen.queryByRole("button", { name: "すべて保存" })).toBeNull();
  });

  it("text形式はコピーボタンを併設しクリップボードへ書き込む", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(<ExportModal result={TEXT_RESULT} format="text" onClose={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "コピー" }));
    expect(writeText).toHaveBeenCalledWith(TEXT_RESULT.files["prompt.txt"]);
    expect(await screen.findByText("コピーしました")).toBeInTheDocument();
  });

  it("wildcard形式はコピーボタンを出さない", () => {
    render(<ExportModal result={WILDCARD_RESULT} format="wildcard" onClose={() => {}} />);
    expect(screen.queryByRole("button", { name: "コピー" })).toBeNull();
  });

  it("閉じるでonCloseを呼ぶ", () => {
    const onClose = vi.fn();
    render(<ExportModal result={TEXT_RESULT} format="text" onClose={onClose} />);
    fireEvent.click(screen.getByRole("button", { name: "閉じる" }));
    expect(onClose).toHaveBeenCalled();
  });
});
