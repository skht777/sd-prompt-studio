import { expect, test } from "@playwright/test";

// starters spec §2: 空ボード → 種を 1 クリック → 空軸に投入 → 直列化反映 → Undo で戻る
test("空ボードで種を適用しUndoで戻せる", async ({ page }) => {
  await page.goto("/");

  // 空ボードではスタートパネルが表示される
  await expect(page.getByTestId("starter-panel")).toBeVisible();

  // 1 枚目の種(静かな放課後)を適用
  await page.getByTestId("starter-card-quiet-afterschool").click();
  await expect(page.getByTestId("slot-subject")).toContainText("1girl");
  await expect(page.getByTestId("slot-location")).toContainText("classroom");

  // パネルは縮退バーへ、直列化に反映される
  await expect(page.getByTestId("starter-panel")).not.toBeVisible();
  await expect(page.getByTestId("starter-bar")).toBeVisible();
  await expect(page.getByTestId("prompt-preview")).toContainText("classroom", {
    timeout: 10_000,
  });

  // Undo で適用分が消え、空ボードに戻ってパネルが再表示される
  await page.getByTestId("starter-undo-toast").getByRole("button", { name: "元に戻す" }).click();
  await expect(page.getByTestId("slot-location")).not.toContainText("classroom");
  await expect(page.getByTestId("starter-panel")).toBeVisible();
});

// キャラ断片との合成: 先に置いた軸は種が触らない(spec §2.2)
test("タグを先に置いてから種を重ねると空軸だけ埋まる", async ({ page }) => {
  await page.goto("/");

  // 検索からタグを 1 つ投入(builder-flow.test.ts と同じ操作)
  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");

  // 縮退バーから展開して種を適用
  await page.getByTestId("starter-bar").click();
  await page.getByTestId("starter-card-quiet-afterschool").click();

  // attire(ユーザーの領分)はそのまま、空いていたシーン軸だけ埋まる
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");
  await expect(page.getByTestId("slot-location")).toContainText("classroom");
});
