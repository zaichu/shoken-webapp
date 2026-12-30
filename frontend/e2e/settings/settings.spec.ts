import type { Page } from '@playwright/test';
import { promises as fs } from 'fs';
import { expect, test, json, paginated, mockSession, mockEmptyFundBalances } from '../support/test';

const DIVIDEND = {
  id: '00000000-0000-0000-0000-000000000001',
  settlement_date: '2024-03-01',
  product: '特定口座',
  account: '架空証券',
  security_code: '9904',
  security_name: '架空自動車',
  unit_price: 30.0,
  shares: 100,
  dividends_before_tax: 3000,
  taxes: 609,
  net_amount_received: 2391,
  created_at: '2024-03-01T00:00:00Z',
};

async function mockAuthorizedAuth(page: Page) {
  await mockSession(page);
}

async function mockReceiptLists(page: Page) {
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([DIVIDEND]))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
}

test('表示設定を変えると localStorage に保存されリロード後も維持される', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.goto('/settings');

  await page
    .getByTestId('setting-amount-unit')
    .getByRole('button', { name: '千円' })
    .click();
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('setting_amount_unit')))
    .toBe('sen');

  await page.reload();
  const unit = page.getByTestId('setting-amount-unit');
  await expect(unit.getByRole('button', { name: '千円' })).toHaveAttribute('aria-pressed', 'true');
  await expect(unit.getByRole('button', { name: '円', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false',
  );
});

test('テーマ設定を変えると localStorage に保存され html の data-theme に反映される', async ({
  page,
}) => {
  await mockAuthorizedAuth(page);
  await page.goto('/settings');

  await page.getByTestId('setting-theme').getByRole('button', { name: 'ダーク' }).click();
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('setting_theme')))
    .toBe('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');

  await page.reload();
  const theme = page.getByTestId('setting-theme');
  await expect(theme.getByRole('button', { name: 'ダーク' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(theme.getByRole('button', { name: 'ライト' })).toHaveAttribute(
    'aria-pressed',
    'false',
  );
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});

test('OS の設定に合わせるテーマでは OS の配色設定に従う', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/settings');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');

  // リロードせず OS 設定が変わったときも追従する
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
});

test('localStorage の値が壊れているとき設定は既定値に戻る', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.addInitScript(() => {
    localStorage.setItem('setting_amount_unit', 'invalid');
    localStorage.setItem('setting_auto_logout_minutes', '7');
    localStorage.setItem('setting_theme', 'sepia');
  });
  await page.goto('/settings');

  const unit = page.getByTestId('setting-amount-unit');
  await expect(unit.getByRole('button', { name: '円', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(
    page.getByTestId('setting-idle-minutes').getByRole('button', { name: '30分' }),
  ).toHaveAttribute('aria-pressed', 'true');
  await expect(
    page.getByTestId('setting-theme').getByRole('button', { name: 'OS の設定に合わせる' }),
  ).toHaveAttribute('aria-pressed', 'true');
});

test('取引明細の初期タブ設定が /receipts の最初のタブに反映される', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await mockReceiptLists(page);
  await page.addInitScript(() => {
    localStorage.setItem('setting_receipts_initial_tab', 'stock');
  });
  await page.goto('/receipts');

  await expect(page.getByRole('tab', { name: /国内株式/ })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(page.getByRole('tab', { name: /配当・分配金/ })).toHaveAttribute(
    'aria-selected',
    'false',
  );
});

test('金額の表示単位設定は合計欄だけに効き、明細の行は1円単位のまま出る', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await mockReceiptLists(page);
  await page.addInitScript(() => {
    localStorage.setItem('setting_amount_unit', 'sen');
  });
  await page.goto('/receipts');

  // 合計欄(集計)は千円表示になり、明細の行は1円単位のまま。
  // 単価(1株配当 30 円)も円のまま出る。単価は PC の表に出ないため、
  // スマホ幅で行の詳細シートを開いて確かめる
  await expect(page.getByText('2.4千円').first()).toBeVisible();
  const rowAmount = page.getByTestId('asset-table-row').getByRole('button', { name: /^税引後 / });
  await expect(rowAmount).toBeVisible();
  await expect(rowAmount).toContainText('¥2,391');
  await page.setViewportSize({ width: 390, height: 844 });
  const card = page.getByTestId('receipt-card').first();
  const rowButton = card.getByTestId('receipt-row-button');
  await expect(rowButton).toBeVisible();
  await rowButton.click();
  const dialog = page.getByTestId('receipt-detail-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('¥30').first()).toBeVisible();
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
});

test('設定の目次は8項目あり各セクションへリンクする', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.goto('/settings');

  const nav = page.getByRole('navigation', { name: '設定セクション' });
  await expect(nav).toBeVisible();
  const links = nav.getByRole('link');
  await expect(links).toHaveCount(8);
  const hrefs = await links.evaluateAll((els) =>
    els.map((el) => el.getAttribute('href')),
  );
  expect(hrefs).toEqual([
    '/settings#account',
    '/settings#display',
    '/settings#data',
    '/settings#security',
    '/settings#devices',
    '/settings#login-history',
    '/settings#operation-log',
    '/settings#danger',
  ]);
});

test.describe('設定の目次(PC)', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('ログイン通知を読み込んでも登録端末の見出しが動かない', async ({ page }) => {
    await mockAuthorizedAuth(page);
    const notify = Promise.withResolvers<void>();
    await page.route(/\/api\/v1\/notification-settings$/, async (route) => {
      await notify.promise;
      await route.fulfill(json({ login_notify_enabled: true }));
    });
    await page.goto('/settings');
    const heading = page.locator('#devices-heading');
    await expect(heading).toBeVisible();
    const before = await heading.boundingBox();
    notify.resolve();
    await expect(page.getByTestId('setting-login-notify')).toBeVisible();
    expect(await heading.boundingBox()).toEqual(before);
  });

  test('目次を押すと押した項目が強調され見出しが上部ナビに隠れない', async ({ page }) => {
    await mockAuthorizedAuth(page);
    await page.route(/\/api\/v1\/notification-settings$/, (route) =>
      route.fulfill(json({ login_notify_enabled: true })),
    );
    const history = Array.from({ length: 14 }, (_, index) => ({
      occurred_at: `2026-10-${String(31 - index).padStart(2, '0')}T00:12:00Z`,
      result: 'success',
      country: 'JP',
      region: 'Tokyo',
      browser: 'chrome',
      os: 'windows',
    }));
    await page.route(/\/api\/v1\/login-history(?:\?.*)?$/, (route) =>
      route.fulfill(json({ data: history })),
    );
    const devices = Array.from({ length: 6 }, (_, index) => ({
      id: `device-${index + 1}`,
      last_used_at: '2026-10-31T00:12:00Z',
      country: 'JP',
      region: 'Tokyo',
      browser: 'chrome',
      os: 'windows',
      is_current: index === 0,
    }));
    await page.route(/\/api\/v1\/devices$/, (route) =>
      route.fulfill(json({ data: devices })),
    );
    await page.goto('/settings');
    await page.waitForSelector('#login-history tbody tr');
    await page.waitForSelector('#devices li');

    const items = [
      ['settings-toc-account', 'account-heading'],
      ['settings-toc-display', 'display-heading'],
      ['settings-toc-data', 'data-heading'],
      ['settings-toc-security', 'security-heading'],
      ['settings-toc-login-history', 'login-history-heading'],
      ['settings-toc-devices', 'devices-heading'],
      ['settings-toc-danger', 'danger-heading'],
    ] as const;
    for (const [testid, heading] of items) {
      const link = page.getByTestId(testid);
      await link.click();
      await expect(link).toHaveAttribute('aria-current', 'true');
      for (const [other] of items) {
        if (other !== testid) {
          await expect(page.getByTestId(other)).not.toHaveAttribute('aria-current', 'true');
        }
      }
      const geometry = await page.evaluate((headingId: string) => {
        const headingElement = document.getElementById(headingId);
        const header = document.querySelector('.pc-header');
        if (!headingElement || !header) {
          return null;
        }
        const headingRect = headingElement.getBoundingClientRect();
        const headerRect = header.getBoundingClientRect();
        return {
          top: headingRect.top,
          headerBottom: headerRect.bottom,
          viewportHeight: window.innerHeight,
        };
      }, heading);
      expect(geometry).not.toBeNull();
      // 末尾の項目は上端まで届かなくてもよいが、見出しは上部ナビの下に出る
      expect(geometry!.top).toBeGreaterThanOrEqual(geometry!.headerBottom - 1);
      expect(geometry!.top).toBeLessThan(geometry!.viewportHeight);
    }
  });
});

test('危険な操作の5つのボタンは押す対象が名前で区別できる', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.goto('/settings');

  const danger = page.locator('#danger');
  const buttons = danger.getByRole('button', { name: '削除' });
  const links = danger.getByRole('link', { name: '削除' });
  await expect(buttons).toHaveCount(1);
  await expect(links).toHaveCount(4);
  const names = await buttons.evaluateAll((elements) =>
    elements.map((element) => element.textContent?.trim() ?? ''),
  );
  const linkNames = await links.evaluateAll((elements) =>
    elements.map((element) => element.textContent?.trim() ?? ''),
  );
  const all = [...names, ...linkNames].filter((name) => name.length > 0);
  expect(all).toHaveLength(5);
  for (const name of all) {
    expect(name).toContain('削除');
  }
  expect(new Set(all).size).toBe(all.length);
});

test('配当金のCSVエクスポートがダウンロードされ内容に個人情報を含まない', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([DIVIDEND]))),
  );
  await page.goto('/settings');

  const downloadPromise = page.waitForEvent('download');
  await page.getByTestId('export-dividends').click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toMatch(/^dividends_\d{4}-\d{2}-\d{2}\.csv$/);

  const path = await download.path();
  const content = await fs.readFile(path!, 'utf8');
  expect(content).toContain('入金日');
  expect(content).toContain('架空自動車');
  expect(content).not.toContain('test@example.com');
});

const STOCK = {
  id: 'stock-1',
  security_code: '9904',
  security_name: '架空自動車',
  account: '特定',
  shares: 100,
  average_purchase_price: 900,
  total_purchase_amount: 90000,
  current_price: 1000,
  daily_change: 10,
  created_at: '2024-03-01T00:00:00Z',
};

test('投信残高の取得に失敗したら株式だけの資産管理CSVを保存しない', async ({ page }) => {
  await mockAuthorizedAuth(page);
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([STOCK]))),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json({ message: 'error' }, 400)),
  );
  let downloads = 0;
  page.on('download', () => downloads++);
  await page.goto('/settings');
  const response = page.waitForResponse(/\/fund-balances\?/);
  await page.getByTestId('export-asset-balances').click();
  await response;
  await expect(page.locator('#data')).toContainText(/失敗/);
  expect(downloads).toBe(0);
});

for (const { total, replaced } of [
  { total: 1001, replaced: true },
  { total: 1001, replaced: false },
  { total: 1000, replaced: false },
]) {
  const outcome = replaced ? '同件数で全置換したら保存しない' : '変更がなければ保存する';
  test(`資産管理CSV（${total}件）は取得中に${outcome}`, async ({ page }) => {
    await mockAuthorizedAuth(page);
    await mockEmptyFundBalances(page);
    const requests: number[][] = [];
    await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) => {
      const params = new URL(route.request().url()).searchParams;
      const current = Number(params.get('page'));
      const size = Number(params.get('per_page'));
      const start = (current - 1) * size;
      const version = replaced && requests.length > 0 ? 'new' : 'old';
      requests.push([current, size]);
      const data = Array.from({ length: Math.min(size, total - start) }, (_, i) => ({
        ...STOCK,
        id: `${version}-${start + i}`,
        security_name: `架空自動車${version}-${start + i}`,
      }));
      return route.fulfill(json(paginated(data, { page: current, per_page: size, total })));
    });
    let downloads = 0;
    page.on('download', () => downloads++);
    await page.goto('/settings');
    await page.getByTestId('export-asset-balances').click();
    if (replaced) {
      await expect(page.locator('#data')).toContainText(/取得中.*変更/);
      expect(downloads).toBe(0);
    } else {
      await expect.poll(() => downloads).toBe(1);
    }
    expect(requests).toEqual(total === 1000 ? [[1, 1000]] : [[1, 1000], [2, 1000], [1, 1]]);
  });
}

test('配当金CSVの応答前にログアウト通知を受けたら保存しない', async ({ page }) => {
  await mockAuthorizedAuth(page);
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  const path = /\/api\/v1\/dividends(?:\?.*)?$/;
  await page.route(path, async route => {
    await gate;
    await route.fulfill(json(paginated([DIVIDEND])));
  });
  await page.goto('/settings');
  const request = page.waitForRequest(path);
  await page.getByTestId('export-dividends').click();
  await request;
  await page.evaluate(() => new BroadcastChannel('shoken_session').postMessage('logout'));
  await expect(page).toHaveURL(/\/login/);
  const response = page.waitForResponse(path);
  const download = page.waitForEvent('download', { timeout: 1500 }).catch(() => null);
  release();
  await (await response).finished();
  expect(await download).toBeNull();
});

test('国内株式の取得中に設定を離れたら取引履歴CSVの投資信託を取得しない', async ({ page }) => {
  await mockAuthorizedAuth(page);
  const { promise: gate, resolve: release } = Promise.withResolvers<void>();
  const stocks = /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/;
  await page.route(stocks, async route => {
    await gate;
    await route.fulfill(json(paginated([])));
  });
  await page.goto('/settings');
  const request = page.waitForRequest(stocks);
  await page.getByTestId('export-transactions').click();
  await request;
  await page.locator('a[href="/search"]').first().click();
  await expect(page).toHaveURL(/\/search/);
  const response = page.waitForResponse(stocks);
  const funds = page.waitForRequest(/\/mutual-fund-transactions\?/, { timeout: 1500 }).catch(() => null);
  release();
  await (await response).finished();
  expect(await funds).toBeNull();
});

test('配当金の取得中に先頭へ追加された場合は全ページを取り直してCSVに保存する', async ({ page }) => {
  await mockAuthorizedAuth(page);
  const rows = Array.from({ length: 1002 }, (_, index) => ({
    ...DIVIDEND,
    id: `00000000-0000-0000-0000-${String(index + 1).padStart(12, '0')}`,
    security_name: `架空商事${index}`,
  }));
  const pages: number[] = [];
  const summaries: number[] = [];
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const current = Number(params.get('page'));
    if (params.has('include_summary')) summaries.push(current);
    const size = Number(params.get('per_page'));
    const list = pages.length === 0 ? rows.slice(1) : rows;
    pages.push(current);
    const data = list.slice((current - 1) * size, current * size);
    return route.fulfill(
      json(paginated(data, { page: current, per_page: size, total: list.length })),
    );
  });
  await page.goto('/settings');
  const downloadPromise = page.waitForEvent('download');
  await page.getByTestId('export-dividends').click();
  const download = await downloadPromise;
  const content = await fs.readFile(await download.path(), 'utf8');
  const names = content.trim().split('\n').slice(1).map((line) => line.split(',')[4]);
  expect(names.sort()).toEqual(rows.map((row) => row.security_name).sort());
  expect(pages).toEqual([1, 2, 1, 2]);
  expect(summaries).toEqual([]);
});

test('再取得後も配当金のIDが重複したら理由を表示して保存しない', async ({ page }) => {
  await mockAuthorizedAuth(page);
  let requests = 0;
  let downloads = 0;
  page.on('download', () => downloads++);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
    requests++;
    return route.fulfill(json(paginated([DIVIDEND, DIVIDEND])));
  });
  await page.goto('/settings');
  await page.getByTestId('export-dividends').click();
  await expect(page.locator('#data')).toContainText(/取得中.*変更/);
  expect(requests).toBe(2);
  expect(downloads).toBe(0);
});
