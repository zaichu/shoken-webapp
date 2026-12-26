import type { Locator, Page } from '@playwright/test';
import { expect, test, json, mockSession } from '../support/test';

// 1株配当が取得できる銘柄
const WITH_DIVIDEND = {
  id: 'asset-balance-1',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9904',
  security_name: '架空自動車',
  account: '特定',
  shares: 100,
  average_purchase_price: 2500,
  total_purchase_amount: 250000,
  current_price: 2600,
  daily_change: 50,
  price_as_of: '2026-01-01',
};

// 1株配当が取得できる銘柄(2件目)
const SECOND_WITH_DIVIDEND = {
  ...WITH_DIVIDEND,
  id: 'asset-balance-2',
  security_code: '9914',
  security_name: '架空エレクトロニクス',
  shares: 50,
  average_purchase_price: 3000,
  total_purchase_amount: 150000,
  current_price: 3200,
};

// 1株配当の取得に失敗した銘柄
const FAILED_DIVIDEND = {
  ...WITH_DIVIDEND,
  id: 'asset-balance-3',
  security_code: '9920',
  security_name: '架空精密機器',
};

// 無配(0円)の銘柄
const ZERO_DIVIDEND = {
  ...WITH_DIVIDEND,
  id: 'asset-balance-4',
  security_code: '9921',
  security_name: '架空食品工業',
};

// 1株配当の応答に含まれない銘柄
const NO_DIVIDEND = {
  ...WITH_DIVIDEND,
  id: 'asset-balance-5',
  security_code: '9922',
  security_name: '架空総合化学',
};

const STOCKS = [
  WITH_DIVIDEND,
  SECOND_WITH_DIVIDEND,
  FAILED_DIVIDEND,
  ZERO_DIVIDEND,
  NO_DIVIDEND,
];

const DIVIDEND_ITEMS = [
  {
    security_code: '9904',
    dividend_per_share: 90,
    status: 'ok',
    fetched_at: '2026-01-01T00:00:00Z',
    is_stale: false,
  },
  {
    security_code: '9914',
    dividend_per_share: 70,
    status: 'ok',
    fetched_at: '2026-01-01T00:00:00Z',
    is_stale: false,
  },
  {
    security_code: '9920',
    dividend_per_share: null,
    status: 'error',
    fetched_at: null,
    is_stale: false,
  },
  {
    security_code: '9921',
    dividend_per_share: 0,
    status: 'zero',
    fetched_at: '2026-01-01T00:00:00Z',
    is_stale: false,
  },
];

async function setupMocks(page: Page) {
  await mockSession(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        data: STOCKS,
        total: STOCKS.length,
        page: 1,
        per_page: 1000,
      }),
    ),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  // 投信分配金の集計は配当履歴 API を使う。空応答にして株式の見積もりだけにする
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 1000 })),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: DIVIDEND_ITEMS })),
  );
}

// 見出しの文字から列の位置を引く(列の並びが変わっても値を特定できるように)
async function columnIndex(table: Locator, label: string) {
  const headers = await table.getByRole('columnheader').allTextContents();
  const index = headers.findIndex((text) => text.includes(label));
  expect(index).toBeGreaterThanOrEqual(0);
  return index;
}

test('国内株式の表に1株配当の列があり、1株配当と年間予想配当が整合する', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 1680, height: 900 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-stock').click();

  const table = page.getByTestId('asset-holdings-table');
  await expect(table).toBeVisible();

  // 1株配当は年間予想配当の左の独立した列
  const perShareIndex = await columnIndex(table, '1株配当');
  const annualIndex = await columnIndex(table, '年間予想配当');
  expect(annualIndex).toBeGreaterThan(perShareIndex);

  // 取得できた銘柄は1株配当と年間予想配当(1株配当×数量)が出る
  const priced = table.getByRole('row', { name: /架空自動車/ });
  await expect(priced.getByRole('cell').nth(perShareIndex)).toHaveText('¥90');
  await expect(priced.getByRole('cell').nth(annualIndex)).toHaveText('¥9,000');

  // 無配は無配と出す
  const zero = table.getByRole('row', { name: /架空食品工業/ });
  await expect(zero.getByRole('cell').nth(perShareIndex)).toHaveText('無配');

  // 取得失敗と、応答に無い銘柄は取得できないと出す
  const failed = table.getByRole('row', { name: /架空精密機器/ });
  await expect(failed.getByRole('cell').nth(perShareIndex)).toHaveText('取得できません');
  const missing = table.getByRole('row', { name: /架空総合化学/ });
  await expect(missing.getByRole('cell').nth(perShareIndex)).toHaveText('取得できません');

  // 合計は取得できた銘柄だけ(90×100 + 70×50)
  const kpi = page.getByTestId('portfolio-kpi-grid');
  await expect(kpi).toContainText('¥12,500');
});

test('スマホの行は名前と評価額・損益を出し配当の内訳は詳細に回す', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-stock-mobile').click();

  const row = page.getByTestId('asset-compact-row').filter({ hasText: '架空自動車' });
  await expect(row).toBeVisible();

  await expect(row.locator('.list-row-name')).toContainText('架空自動車');
  await expect(row.locator('.list-row-meta')).toContainText('9904');
  await expect(row.locator('.list-row-meta')).toContainText('100株');
  // 行に配当の内訳は出さず、中央ダイアログで確かめる
  await expect(row).not.toContainText('1株 ¥90');
  await row.getByTestId('asset-row-button').click();
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('1株配当');
  await expect(dialog).toContainText('¥90');
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
});

test('「すべて」タブの株式行にも1株配当が出る', async ({ page }) => {
  await setupMocks(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/assetbalance');
  await page.getByTestId('asset-kind-tab-all').click();

  const table = page.getByTestId('asset-merged-table');
  await expect(table).toBeVisible();

  const index = await columnIndex(table, '1株配当');
  const row = table.getByRole('row', { name: /架空自動車/ });
  await expect(row.getByRole('cell').nth(index)).toHaveText('¥90');
});

for (const [tab, width] of [['stock', 1280], ['stock', 390], ['all', 390]] as const) {
  test(`配当予想が後から届いても開いた銘柄の詳細に反映される (${tab} ${width})`, async ({ page }) => {
    await setupMocks(page);
    await page.setViewportSize({ width, height: 844 });
    const estimates = Promise.withResolvers<void>();
    await page.route('**/api/v1/dividend-per-share-estimates**', async (route) => {
      await estimates.promise;
      await route.fulfill(json({ items: DIVIDEND_ITEMS }));
    });
    await page.goto(`/assetbalance?tab=${tab}`);
    if (width === 390) {
      await page.getByTestId('asset-compact-row').filter({ hasText: '架空自動車' })
        .getByTestId('asset-row-button').click();
    } else {
      await page.getByRole('row', { name: /架空自動車/ }).press('Enter');
    }
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('架空自動車');
    estimates.resolve();
    await expect(dialog).toContainText('¥9,000');
    await expect(dialog).toContainText('架空自動車');
    await dialog.getByTestId('detail-dialog-close').click();
    await expect(dialog).toBeHidden();
  });
}

test('推定の初回レスポンス後に配当値が表示される(PC)', async ({ page }) => {
  await mockSession(page);
  await page.setViewportSize({ width: 1680, height: 900 });
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: STOCKS.slice(0, 1), total: 1, page: 1, per_page: 1000 })),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 1000 })),
  );
  let releaseEstimate!: () => void;
  const estimateResponse = new Promise<void>((resolve) => { releaseEstimate = resolve; });
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, async (route) => {
    await estimateResponse;
    await route.fulfill(json({ items: [DIVIDEND_ITEMS[0]] }));
  });
  await page.goto('/assetbalance?tab=stock');
  const table = page.getByTestId('asset-holdings-table');
  // 表の描画前に列見出しを引くと空になるため、先に表を待つ(他テストと同じ)
  await expect(table).toBeVisible();
  const row = table.getByRole('row', { name: /架空自動車/ });
  const perShareIndex = await columnIndex(table, '1株配当');
  const annualIndex = await columnIndex(table, '年間予想配当');
  // 推定の応答前は取得中と出す(取得失敗と区別する)
  await expect(row.getByRole('cell').nth(perShareIndex)).toHaveText('取得中…');
  await expect(row.getByRole('cell').nth(annualIndex)).toHaveText('取得中…');
  releaseEstimate();
  await expect(row.getByRole('cell').nth(perShareIndex)).toHaveText('¥90');
  await expect(row.getByRole('cell').nth(annualIndex)).toHaveText('¥9,000');
  await expect(page.getByTestId('portfolio-kpi-grid')).toContainText('¥9,000');
  await expect(page.getByTestId('portfolio-kpi-grid')).toContainText('3.60%');
});

test('推定の初回レスポンス後に配当値が表示される(スマホ)', async ({ page }) => {
  await mockSession(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: STOCKS.slice(0, 1), total: 1, page: 1, per_page: 1000 })),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 0 })),
  );
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [], total: 0, page: 1, per_page: 1000 })),
  );
  let releaseEstimate!: () => void;
  const estimateResponse = new Promise<void>((resolve) => { releaseEstimate = resolve; });
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, async (route) => {
    await estimateResponse;
    await route.fulfill(json({ items: [DIVIDEND_ITEMS[0]] }));
  });
  await page.goto('/assetbalance?tab=stock');
  const row = page.getByTestId('asset-compact-row').filter({ hasText: '架空自動車' });
  await expect(row).toBeVisible();
  await expect(page.getByTestId('asset-holding-dialog')).toHaveCount(0);
  releaseEstimate();
  await row.getByTestId('asset-row-button').click();
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toContainText('¥90');
  await expect(dialog).toContainText('¥9,000');
});
