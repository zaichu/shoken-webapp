import type { Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

const STOCKS = Array.from({ length: 60 }, (_, index) => ({
  id: `asset-${index}`,
  created_at: '2026-01-01T00:00:00Z',
  security_code: String(9901 + index),
  security_name: `架空銘柄${index}`,
  shares: 100,
  average_purchase_price: 1000,
  total_purchase_amount: 100_000,
  current_price: 1100 - index,
  daily_change: 50,
}));

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/**', (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(STOCKS))));
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })));
  await page.route(/\/api\/v1\/stocks\/\d+/, (route) => {
    const code = new URL(route.request().url()).pathname.split('/').at(-1);
    const row = STOCKS.find((stock) => stock.security_code === code);
    return route.fulfill(json({ code, name: row?.security_name }));
  });
});

const scrollTop = (page: Page) => page.locator('#main-content').evaluate((main) => main.scrollTop);
const back = (page: Page) => page.locator('.page-back-link');

for (const [name, width] of [['PC', 1280], ['スマホ', 390]] as const) {
  test(`資産管理の一覧の途中から銘柄を開いて戻ると、同じタブの同じ位置に戻る(${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/assetbalance');
    await page.getByRole('tab', { name: /国内株式/ }).click();
    const target = page.getByText('架空銘柄40', { exact: true }).locator('visible=true');
    await target.scrollIntoViewIfNeeded();
    const before = await scrollTop(page);
    expect(before).toBeGreaterThan(500);
    await target.click();
    if (width === 390) {
      await page.getByRole('dialog').getByRole('link').click();
    }
    await expect(page).toHaveURL('/search?code=9941');

    await expect(back(page)).toHaveText('資産管理に戻る');
    await back(page).click();
    await expect(page).toHaveURL('/assetbalance?tab=stock');
    await expect.poll(() => scrollTop(page)).toBe(before);

    await page.goForward();
    await expect(page).toHaveURL('/search?code=9941');
    await expect.poll(() => scrollTop(page)).toBe(0);
    // 詳細で読み込み直しても、来た画面と位置を覚えている
    await page.reload();
    await expect(back(page)).toHaveText('資産管理に戻る');
    await page.goBack();
    await expect.poll(() => scrollTop(page)).toBe(before);
  });
}

test('ホームから開いた銘柄と CSV管理は、ホームに戻る', async ({ page }) => {
  await page.goto('/');
  await page.getByTestId('home-pnl-card').getByRole('link', { name: /架空銘柄0/ }).click();
  await expect(back(page)).toHaveText('ホームに戻る');
  await back(page).click();
  await expect(page).toHaveURL('/');

  await page.getByRole('button', { name: /アカウント|テスト/ }).first().click();
  await page.getByRole('menuitem', { name: 'CSV管理' }).click();
  await expect(back(page)).toHaveText('ホームに戻る');
});

test('URL を直接開いた画面と、ナビから検索した銘柄は、資産管理に戻る', async ({ page }) => {
  await page.goto('/csv');
  await expect(back(page)).toHaveText('資産管理に戻る');
  await back(page).click();
  await expect(page).toHaveURL('/assetbalance');

  await page.getByRole('navigation').getByRole('link', { name: '銘柄検索' }).locator('visible=true').click();
  await expect(page).toHaveURL('/search');
  await expect(back(page)).toHaveCount(0);
});
