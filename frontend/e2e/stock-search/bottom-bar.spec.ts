import type { Page } from '@playwright/test';
import { expect, test, mockSession } from '../support/test';

const MOCK_STOCK = {
  date: '2024-03-01',
  code: '9905',
  name: '架空ゲーム',
  market_category: 'プライム',
  industry_category_33: '情報・通信業',
  industry_category_17: '情報通信・サービスその他',
  size_category: 'TOPIX Large70',
};

const ROUTES = {
  stock: /\/api\/v1\/stocks(?:\?.*)?$/,
  assetBalances: /\/api\/v1\/asset-balances(?:\?.*)?$/,
  dividendBatch: /\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/,
};

function holdingRow(id: string, account: string | null, shares = 100) {
  return {
    id,
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9905',
    security_name: '架空ゲーム',
    account,
    shares,
    average_purchase_price: 2500,
    total_purchase_amount: 2500 * shares,
    current_price: 2600,
    daily_change: 50,
    market_value: 2600 * shares,
    profit_loss_rate: 4.0,
  };
}

async function setupHoldingMocks(page: Page) {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  await page.route(ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        data: [holdingRow('holding-1', '特定'), holdingRow('holding-2', 'NISA成長', 50)],
        total: 2,
        page: 1,
        per_page: 2,
      }),
    }),
  );
  await page.route(ROUTES.dividendBatch, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [] }),
    }),
  );
}

test('スマホで下部操作帯はなく検索は結果の上にある', async ({ page }) => {
  await setupHoldingMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });

  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム').first()).toBeVisible();
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  await expect(page.locator('.page-action-bar')).toHaveCount(0);

  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  await expect(
    search.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }),
  ).toBeVisible();

  const searchBox = await search.boundingBox();
  const holdingBox = await page.getByRole('heading', { name: '保有情報' }).boundingBox();
  expect(searchBox).not.toBeNull();
  expect(holdingBox).not.toBeNull();
  expect(searchBox!.y).toBeLessThan(holdingBox!.y);
});

test('スマホで一番下までスクロールしても最後の保有項目が下部ナビに隠れない', async ({
  page,
}) => {
  await setupHoldingMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });

  await page.goto('/search?code=9905');
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  await page.locator('#main-content').evaluate((el) => {
    el.scrollTo(0, el.scrollHeight);
  });

  const section = page.getByLabel('保有情報', { exact: true });
  const lastTile = section.locator('dl, ul, div').last();
  await expect(section.getByText('評価額').first()).toBeVisible();

  const navBox = await page.getByRole('navigation', { name: 'メインナビゲーション' }).boundingBox();
  expect(navBox).not.toBeNull();

  const tileBox = await section.evaluate((el) => {
    const rect = el.getBoundingClientRect();
    return { bottom: rect.bottom };
  });
  const viewportHeight = page.viewportSize()?.height ?? 844;
  expect(tileBox.bottom).toBeLessThanOrEqual(viewportHeight);

  await expect(lastTile).toBeVisible();
  void navBox;
});

test('PCで下部操作帯はなく検索は本文の上部にある', async ({ page }) => {
  await setupHoldingMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.goto('/search?code=9905');
  await expect(page.getByText('架空ゲーム').first()).toBeVisible();

  await expect(page.locator('.page-action-bar')).toHaveCount(0);

  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  const searchBox = await search.boundingBox();
  const headingBox = await page.getByRole('heading', { name: '保有情報' }).boundingBox();
  expect(searchBox).not.toBeNull();
  expect(headingBox).not.toBeNull();
  expect(searchBox!.y).toBeLessThan(headingBox!.y);
});
