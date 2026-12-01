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
  current_price: 2600,
  prev_close: 2550,
  price_as_of: '2026-10-20',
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

test('スマホで検索は銘柄結果より上に1つだけある', async ({ page }) => {
  await setupHoldingMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });

  await page.goto('/search?code=9905');
  const stockHeading = page.getByRole('heading', { name: '架空ゲーム' });
  await expect(stockHeading).toBeVisible();
  await expect(page.getByRole('heading', { name: '保有情報' })).toBeVisible();

  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  await expect(
    search.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }),
  ).toBeVisible();

  const searchBox = await search.boundingBox();
  const stockBox = await stockHeading.boundingBox();
  expect(searchBox).not.toBeNull();
  expect(stockBox).not.toBeNull();
  expect(searchBox!.y + searchBox!.height).toBeLessThanOrEqual(stockBox!.y);

  const topmost = await page.evaluate(() => {
    const nav = [...document.querySelectorAll('nav[aria-label="メインナビゲーション"]')].find(
      (el) => el.getBoundingClientRect().height > 0,
    );
    if (!nav) return { found: false, nullHit: false, inSearch: false, overlaid: false };
    const navTop = nav.getBoundingClientRect().top;
    const el = document.elementFromPoint(window.innerWidth / 2, navTop - 2);
    if (el === null) return { found: true, nullHit: true, inSearch: false, overlaid: false };
    return {
      found: true,
      nullHit: false,
      inSearch: el.closest('[role="search"]') !== null,
      overlaid: getComputedStyle(el).position === 'sticky' || getComputedStyle(el).position === 'fixed',
    };
  });
  expect(topmost.found).toBe(true);
  expect(topmost.nullHit).toBe(false);
  expect(topmost.inSearch).toBe(false);
  expect(topmost.overlaid).toBe(false);
});

test('スマホで一番下までスクロールしても保有情報が下部ナビに隠れない', async ({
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
  // SummaryBand は PC 用とスマホ用を両方描画し、複数口座では合計と口座ごとに帯が出るため、
  // 表示中のスマホ帯の先頭に絞る
  await expect(section.locator('.summary-band-rows dt', { hasText: '評価額' }).first()).toBeVisible();

  const navBox = await page.getByRole('navigation', { name: 'メインナビゲーション' }).boundingBox();
  const sectionBox = await section.boundingBox();
  expect(navBox).not.toBeNull();
  expect(sectionBox).not.toBeNull();
  expect(sectionBox!.y + sectionBox!.height).toBeLessThanOrEqual(navBox!.y);

  const searchBox = await page.getByRole('search', { name: '銘柄検索' }).boundingBox();
  if (searchBox !== null && sectionBox !== null) {
    const disjoint =
      searchBox.y + searchBox.height <= sectionBox.y ||
      searchBox.y >= sectionBox.y + sectionBox.height;
    expect(disjoint).toBe(true);
  }
});

test('PCで検索は銘柄結果より上に1つだけある', async ({ page }) => {
  await setupHoldingMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.goto('/search?code=9905');
  const stockHeading = page.getByRole('heading', { name: '架空ゲーム' });
  await expect(stockHeading).toBeVisible();

  const search = page.getByRole('search', { name: '銘柄検索' });
  await expect(search).toHaveCount(1);
  const searchBox = await search.boundingBox();
  const stockBox = await stockHeading.boundingBox();
  expect(searchBox).not.toBeNull();
  expect(stockBox).not.toBeNull();
  expect(searchBox!.y + searchBox!.height).toBeLessThanOrEqual(stockBox!.y);
});
