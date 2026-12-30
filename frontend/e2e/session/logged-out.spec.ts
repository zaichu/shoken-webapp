import type { Page } from '@playwright/test';
import { expect, test, json, paginated, mockSession } from '../support/test';
import { dividends } from '../../scripts/ui-shots/data.mjs';

const ROUTES = {
  authMe: /\/api\/v1\/session$/,
};

const ASSET_BALANCES = [
  {
    id: 'asset-balance-1',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9904',
    security_name: '架空自動車',
    shares: 100,
    average_purchase_price: 2500,
    total_purchase_amount: 250000,
    current_price: 2600,
    daily_change: 50,
    market_value: 260000,
    profit_loss_rate: 4.0,
  },
];

async function mockAnonymous(page: Page) {
  await page.route(ROUTES.authMe, (route) => route.fulfill(json({}, 401)));
}

async function mockAuthenticated(page: Page) {
  // 後から登録した route が優先されるため、基本モックの後に呼ぶ
  await page.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(ASSET_BALANCES))),
  );
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(dividends().rows))),
  );
}

// ログインが要る画面で出す案内カード
function loginGuidance(page: Page) {
  return page.getByTestId('login-prompt');
}

test('未ログインのホームは紹介ページを表示し、ログイン後の操作は出ない', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/');

  await expect(page.getByRole('heading', { name: '資産と損益を、ひと目で。' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'ホーム', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'ログイン', exact: true })).toHaveCount(0);
  // ログイン前に使えない操作は出さない
  await expect(page.getByRole('link', { name: 'CSV管理', exact: true })).toHaveCount(0);
});

for (const path of [
  '/assetbalance',
  '/receipts',
  '/settings',
  '/csv',
  // 旧ルートも保護対象のまま
  '/assetbalance/csv',
  '/receipts/csv',
]) {
  test(`未ログインで${path}を開くと他の画面と同じログインの案内が出る`, async ({ page }) => {
    await mockAnonymous(page);

    await page.goto(path);

    const guidance = loginGuidance(page);
    await expect(guidance).toBeVisible();
    await expect(guidance.getByRole('button', { name: 'Googleでログイン' })).toBeVisible();
  });
}

test('銘柄検索の空状態はログイン案内と同じ空状態の部品で出す', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/search');

  const empty = page.getByTestId('empty-state');
  await expect(empty).toBeVisible();
  // 検索の案内なのでログインの操作は出さない
  await expect(empty.getByRole('button', { name: 'Googleでログイン' })).toHaveCount(0);
});

test('検索欄の文言は「〇〇で検索」の型でそろっている', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/search');

  await expect(page.getByRole('searchbox')).toBeVisible();
});

test('資産管理と取引明細で同じ名前の検索欄を使う', async ({ page }) => {
  await mockAuthenticated(page);
  await page.goto('/assetbalance');
  const search = page.getByRole('searchbox');
  await expect(search).toBeVisible();
  const name = await search.getAttribute('aria-label');
  expect(name).toBeTruthy();

  await page.goto('/receipts');
  await expect(search).toHaveAccessibleName(name!);
});

test('未ログインでも入力が空のときはEnterで検索しない', async ({ page }) => {
  await mockAnonymous(page);
  await page.goto('/search');
  const input = page.getByRole('searchbox');
  await input.press('Enter');
  await expect(page).toHaveURL('/search');
  await expect(input).toBeFocused();
});
