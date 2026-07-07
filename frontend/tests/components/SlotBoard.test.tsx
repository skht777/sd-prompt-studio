import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { SlotBoard } from "../../src/components/SlotBoard";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

describe("SlotBoard", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots() });
  });

  it("11スロットのセクションを固定表示する", () => {
    render(<SlotBoard />);
    expect(screen.getAllByRole("heading", { level: 3 })).toHaveLength(11);
    expect(screen.getByTestId("slot-attire")).toBeInTheDocument();
  });

  it("チップの削除ボタンでタグを外せる", () => {
    useSlotStore.getState().addTag("attire", "school uniform");
    render(<SlotBoard />);
    fireEvent.click(screen.getByRole("button", { name: "school uniform を削除" }));
    expect(useSlotStore.getState().slots.attire).toHaveLength(0);
  });

  it("上下ボタンで並び替えでき境界はdisabled", () => {
    useSlotStore.getState().addTag("attire", "a");
    useSlotStore.getState().addTag("attire", "b");
    render(<SlotBoard />);

    expect(screen.getByRole("button", { name: "a を上へ" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "b を下へ" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "b を上へ" }));
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual(["b", "a"]);
  });
});
