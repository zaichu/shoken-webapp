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

const MOCK_STOCK_2 = {
  ...MOCK_STOCK,
  code: '9906',
  name: '架空エレクトロニクス',
};

const ROUTES = {
  stock: /\/api\/v1\/stocks(?:\?.*)?$/,
  candidates: /\/api\/v1\/stocks\/search(?:\?.*)?$/,
  assetBalances: /\/api\/v1\/asset-balances(?:\?.*)?$/,
  dividendBatch: /\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/,
};

async function mockEmptyBalances(page: Page) {
  await page.route(ROUTES.assetBalances, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ data: [], total: 0, page: 1, per_page: 0 }),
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

test('検索入力欄は名前と自動修正無効を持つ', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );

  await page.goto('/search');
  const input = page.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' });
  await expect(input).toHaveAttribute('name', 'q');
  await expect(input).toHaveAttribute('autocapitalize', 'off');
  await expect(input).toHaveAttribute('spellcheck', 'false');
});

test('ボタンの検索後は結果の見出しにフォーカスが移る', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  await mockEmptyBalances(page);

  await page.goto('/search');
  await page.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }).fill('9905');
  await page.getByRole('button', { name: '銘柄を検索' }).click();

  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toBeFocused();
  await expect(page.getByTestId('stock-search-status')).toContainText('架空ゲーム');
});

test('キーボードのEnterでも結果の見出しにフォーカスが移る', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(MOCK_STOCK),
    }),
  );
  await mockEmptyBalances(page);

  await page.goto('/search');
  await page.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }).fill('9905');
  await page.keyboard.press('Enter');

  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toBeFocused();
});

test('候補の件数が変わると読み上げと見出しに伝わる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 404,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'not found' }),
    }),
  );
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({
      json: { items: [MOCK_STOCK, MOCK_STOCK_2], total: 25, truncated: true },
    }),
  );
  await mockEmptyBalances(page);

  await page.goto('/search');
  await page.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }).fill('架空');
  await page.getByRole('button', { name: '銘柄を検索' }).click();

  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toBeFocused();
  await expect(heading).toContainText('25');
  await expect(page.getByTestId('stock-search-status')).toContainText('25');
});

test('該当なしでも見出しにフォーカスが移り件数が伝わる', async ({ page }) => {
  await mockSession(page);
  await page.route(ROUTES.stock, (route) =>
    route.fulfill({
      status: 404,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'not found' }),
    }),
  );
  await page.route(ROUTES.candidates, (route) =>
    route.fulfill({ json: { items: [], total: 0, truncated: false } }),
  );
  await mockEmptyBalances(page);

  await page.goto('/search');
  await page.getByRole('searchbox', { name: '銘柄コードまたは銘柄名で検索' }).fill('存在しない架空の名前');
  await page.getByRole('button', { name: '銘柄を検索' }).click();

  const heading = page.getByTestId('stock-search-result-heading');
  await expect(heading).toBeFocused();
  await expect(page.getByTestId('stock-search-status')).toContainText(
    '該当する銘柄が見つかりませんでした',
  );
});
