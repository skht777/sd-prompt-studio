import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { WarningList } from "../../src/components/WarningList";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";
import type { ComposeWarning } from "../../src/types/validate";

const DIALECT: ComposeWarning = {
  rule: "dialect-mix",
  severity: "error",
  message: "Pony 系の方言タグは illustrious 系モデルでは機能しません: score 9",
  targets: [{ axis: "style", tag: "score_9" }],
  fix: { action: "remove_tags", targets: [{ axis: "style", tag: "score_9" }] },
};

const NEGATIVE_FORM: ComposeWarning = {
  rule: "negative-form",
  severity: "warning",
  message: "「without humans」は否定形の表現です。「no humans」への置換を推奨します",
  targets: [{ axis: "subject", tag: "without humans" }],
  fix: {
    action: "replace_tag",
    target: { axis: "subject", tag: "without humans" },
    to: { name: "no humans" },
  },
};

const CONFLICT: ComposeWarning = {
  rule: "conflict",
  severity: "warning",
  message: "「day」と「night」は矛盾する可能性があります",
  targets: [
    { axis: "time_weather", tag: "day" },
    { axis: "time_weather", tag: "night" },
  ],
  fix: {
    action: "choose_remove",
    options: [
      { axis: "time_weather", tag: "day" },
      { axis: "time_weather", tag: "night" },
    ],
  },
};

describe("WarningList", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), dismissed: [] });
  });

  it("severityラベルとメッセージを表示する", () => {
    render(<WarningList warnings={[DIALECT, NEGATIVE_FORM]} />);
    expect(screen.getByText(/Pony 系の方言タグ/u)).toBeInTheDocument();
    expect(screen.getByText("エラー")).toBeInTheDocument();
    expect(screen.getByText("警告")).toBeInTheDocument();
  });

  it("remove_tagsのfixボタンで対象タグがストアから消える", () => {
    useSlotStore.getState().addTag("style", "score_9");
    render(<WarningList warnings={[DIALECT]} />);
    fireEvent.click(screen.getByRole("button", { name: "まとめて削除" }));
    expect(useSlotStore.getState().slots.style).toEqual([]);
  });

  it("replace_tagのfixボタンでタグが置換される", () => {
    useSlotStore.getState().addTag("subject", "without humans");
    render(<WarningList warnings={[NEGATIVE_FORM]} />);
    fireEvent.click(screen.getByRole("button", { name: "「no humans」に置換" }));
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans" }]);
  });

  it("choose_removeは選択肢ごとの削除ボタンを出す", () => {
    useSlotStore.getState().addTag("time_weather", "day");
    useSlotStore.getState().addTag("time_weather", "night");
    render(<WarningList warnings={[CONFLICT]} />);
    fireEvent.click(screen.getByRole("button", { name: "「night」を削除" }));
    expect(useSlotStore.getState().slots.time_weather).toEqual([{ name: "day" }]);
  });

  it("無視で警告が消えdismissedに記録される", () => {
    render(<WarningList warnings={[DIALECT]} />);
    fireEvent.click(screen.getByRole("button", { name: "dialect-mix を無視" }));
    expect(screen.queryByText(/Pony 系の方言タグ/u)).not.toBeInTheDocument();
    expect(useSlotStore.getState().dismissed).toHaveLength(1);
  });

  it("警告が空なら何も描画しない", () => {
    const { container } = render(<WarningList warnings={[]} />);
    expect(container).toBeEmptyDOMElement();
  });
});
