import { expect, test } from "@playwright/test";

// M3b DoD: 画風デザイナー経由の適用(ブレンド重み・LoRA別レーン)が反映される
test("画風デザイナーでブレンドとLoRAを適用すると直列化とサフィックスに反映される", async ({
  page,
}) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  // 軸チップ「画風」との部分一致衝突を避けるためスロット見出しにスコープする
  await page.getByTestId("slot-style").getByRole("button", { name: "🎨 画風デザイナー" }).click();
  const dialog = page.getByRole("dialog", { name: "画風デザイナー" });
  await expect(dialog).toBeVisible();

  // アーティスト検索 → ブレンドへ(ミニカタログの wlop = category 1)
  await dialog.getByPlaceholder(/作家名/u).fill("wlop");
  await dialog.getByRole("button", { name: /wlop を追加/u }).click();

  // 年代チップ
  await dialog.getByRole("button", { name: "newest", exact: true }).click();

  // LoRA 登録 → 選択
  await dialog.getByLabel("LoRA 名").fill("TestLoRA");
  await dialog.getByRole("button", { name: "LoRA を登録" }).click();
  await dialog.getByRole("button", { name: /TestLoRA を追加/u }).click();

  await dialog.getByRole("button", { name: "画風スロットに適用" }).click();
  await expect(dialog).not.toBeVisible();

  await expect(page.getByTestId("slot-style")).toContainText("wlop");
  await expect(page.getByTestId("prompt-preview")).toContainText("(wlop:0.7)", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("lora-suffix")).toContainText("<lora:TestLoRA:");
  await expect(page.getByRole("button", { name: "LoRA 込みでコピー" })).toBeEnabled();
});
