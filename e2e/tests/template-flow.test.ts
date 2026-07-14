import { expect, test } from "@playwright/test";

// M5 DoD: テンプレ(同梱)を開いてボード展開 → 一部差し替え → エクスポートまでの主要フロー
// (M5 設計 §6)。portrait-closeup は framing 軸で target_preset の共起フィクスチャと重ならない
// ため、サジェスト行は共起ゼロ→定番縮退(defaults)を経由する(m4-design §3 状態3)
test("テンプレを開いて差し替えてエクスポートできる", async ({ page }) => {
  await page.goto("/");

  // レシピ一覧を開き、テンプレセクションから portrait-closeup を開く
  // (ボタン名は「レシピ一覧」完全一致 — strict mode 衝突防止。recipe-export.test.ts:28 と同じ導線)
  await page.getByRole("button", { name: "レシピ一覧", exact: true }).click();
  await page.getByRole("button", { name: "ポートレート(アップ) を開く" }).click();

  // ボード展開とプリセット切替を確認。モデルは表示名でなく正確な id で検証する
  // (preset-switch.test.ts の実物どおり getByLabel("モデル") の value で検証)
  await expect(page.getByTestId("slot-subject")).toContainText("1girl");
  await expect(page.getByLabel("モデル")).toHaveValue("illustrious-xl-v10");

  // 一部差し替え1: framing スロットの "close-up" チップを削除ボタンで外す
  // (削除ボタンの aria-label は `${tag.name} を削除` — SlotSection.tsx の実物)
  await page.getByTestId("slot-framing").getByRole("button", { name: "close-up を削除" }).click();
  await expect(page.getByTestId("slot-framing")).not.toContainText("close-up");

  // 一部差し替え2: framing のサジェスト行から候補を1つ投入。
  // mini catalog の共起フィクスチャには portrait-closeup の入力タグと framing 軸の共起が無いため、
  // 定番縮退(seeds/defaults/framing.yaml の「アングル」グループ先頭 = from below)が出る想定
  const row = page.getByTestId("suggest-row-framing");
  await expect(row).toBeVisible({ timeout: 10_000 });
  await row.getByRole("button", { name: "from below をサジェストから追加" }).click();
  await expect(page.getByTestId("slot-framing")).toContainText("from below");

  // プレビューに投入タグが含まれ、close-up が含まれないことを確認
  await expect(page.getByTestId("prompt-preview")).toContainText("from below", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("prompt-preview")).not.toContainText("close-up");

  // エクスポート(text)を実行しダウンロードを確認(export-flow.test.ts と同じ待ち方)
  await page.getByRole("button", { name: "エクスポート ▾" }).click();
  await page.getByRole("button", { name: "テキスト (.txt)" }).click();
  const modal = page.getByRole("dialog", { name: "エクスポート結果" });
  await expect(modal).toContainText("prompt.txt");

  const downloadPromise = page.waitForEvent("download");
  await modal.getByRole("button", { name: "prompt.txt を保存" }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe("prompt.txt");
});
