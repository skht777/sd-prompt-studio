import { expect, test } from "@playwright/test";

test("トップページが表示され、バックエンドと疎通できる", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /sd-prompt-studio/u })).toBeVisible();
  // フロントエンド → Vite proxy → バックエンドの経路で health が返る
  await expect(page.getByTestId("backend-status")).toContainText("ok", { timeout: 10_000 });
});

test("APIヘルスチェックが直接応答する", async ({ request }) => {
  const res = await request.get("/api/health");
  expect(res.ok()).toBeTruthy();
  const body = await res.json();
  expect(body.status).toBe("ok");
});
