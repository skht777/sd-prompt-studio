import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { SlotSection } from "../../src/components/SlotSection";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

function renderSection() {
  const s = useSlotStore.getState();
  return render(
    <SlotSection
      axis="expression"
      tags={useSlotStore.getState().slots.expression}
      onRemove={s.removeTag}
      onMoveUp={s.moveUp}
      onMoveDown={s.moveDown}
    />,
  );
}

describe("重みポップオーバー", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null });
    useSlotStore.getState().addTag("expression", "smile");
  });

  it("チップ名クリックでスライダーが開き重みを設定できる", () => {
    renderSection();
    fireEvent.click(screen.getByRole("button", { name: "smile の重みを編集" }));
    const slider = screen.getByRole("slider", { name: "smile の重み" });
    fireEvent.change(slider, { target: { value: "0.8" } });
    expect(useSlotStore.getState().slots.expression[0].weight).toBe(0.8);
  });

  it("重み付きチップは値を表示しリセットで戻る", () => {
    useSlotStore.getState().setWeight("expression", "smile", 0.8);
    renderSection();
    expect(screen.getByText(":0.8")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "smile の重みを編集" }));
    fireEvent.click(screen.getByRole("button", { name: "リセット" }));
    expect(useSlotStore.getState().slots.expression[0].weight).toBeUndefined();
  });
});
