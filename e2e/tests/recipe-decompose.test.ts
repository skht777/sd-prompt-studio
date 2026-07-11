import { expect, test } from "@playwright/test";

// M2b DoD: インポート(decompose)→ スロット反映 → 警告のワンクリック修正 → 保存 → 一覧に表示
test("インポート→警告修正→レシピ保存の主要フローが通る", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  // インポート: ミニカタログの語彙 + プリセット品質タグ + Pony 方言タグ
  // 空ボードでは PreviewPane の採点 UI が早期 return で消えるため、
  // スタートパネルの補助導線「↥ 取り込む」からインポートを開く
  await page.getByRole("button", { name: "↥ 取り込む" }).click();
  await page
    .getByPlaceholder(/既存のプロンプトを貼り付け/u)
    .fill("masterpiece, 1girl, (smile:0.8), classroom, score_9");
  await page.getByRole("button", { name: "取り込む", exact: true }).click();
  await expect(page.getByText("スロットへ反映しました")).toBeVisible();
  // 品質タグの除去が notes で通知される
  await expect(page.getByText(/品質タグを除去しました/u)).toBeVisible();
  await page.getByRole("button", { name: "閉じる" }).click();

  await expect(page.getByTestId("slot-subject")).toContainText("1girl");
  await expect(page.getByTestId("slot-expression")).toContainText("smile");
  await expect(page.getByTestId("slot-location")).toContainText("classroom");
  await expect(page.getByTestId("slot-other")).toContainText("score 9");

  // 警告: dialect-mix(error)が出て、ワンクリック修正でタグごと消える
  await expect(page.getByTestId("warning-list")).toContainText("Pony 系の方言タグ", {
    timeout: 10_000,
  });
  await page.getByRole("button", { name: "まとめて削除" }).click();
  await expect(page.getByTestId("slot-other")).not.toContainText("score 9");
  // dialect-mix と unknown-tag の両警告が消えて warning-list ごと非表示になるため、
  // コンテナへの not.toContainText ではなくテキスト自体の非表示を見る
  // (要素が消えるケースで not.toContainText がタイムアウトする Playwright の挙動を回避)
  await expect(page.getByText("Pony 系の方言タグ")).not.toBeVisible();

  // レシピ保存 → ヘッダ名反映 → 一覧に表示
  await page.getByRole("button", { name: "保存", exact: true }).click();
  await page.getByLabel("レシピ名").fill("e2e レシピ");
  await page.getByRole("button", { name: "保存する" }).click();
  await expect(page.getByTestId("recipe-name")).toContainText("e2e レシピ");

  await page.getByRole("button", { name: "レシピ一覧" }).click();
  await expect(page.getByRole("dialog", { name: "レシピ一覧" })).toContainText("e2e レシピ");
});
