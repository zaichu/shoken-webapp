import type { Page } from '@playwright/test';
import { expect, test, json, paginated } from '../support/test';
import { listTotal } from '../support/layout';
import {
  chooseCsvFile,
  csvRow,
  importCsvFile,
  mockCsvKindStats,
  openCsvDelete,
  rowStatus,
  savedCount,
} from '../support/csv-page';
import * as path from 'path';

/**
 * 「CSVファイルから取り込み」で種類を選ぶと OS の選択を直接開き、
 * 選んだらプレビューなしでそのまま保存する。結果は行の状態に出る。
 * 安全装置は最新取得と同じ(preview → 有効0件・行エラーで止める → 激減確認 → upload)。
 */

function fixtureDir(): string {
  return path.resolve(test.info().project.testDir, 'fixtures/csv');
}

const USER = {
  id: '00000000-0000-0000-0000-000000000002',
  email: 'test@example.com',
  name: 'テストユーザー',
};

async function mockSessionAndLists(page: Page, counts: Record<string, number>) {
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json(USER)));
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  for (const re of [
    /\/api\/v1\/dividends(?:\?.*)?$/,
    /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/,
    /\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/,
  ]) {
    await page.route(re, (route) => route.fulfill(json(paginated([]))));
  }
  await mockCsvKindStats(page, { counts: () => counts });
}

async function mockPreview(
  page: Page,
  pattern: RegExp,
  response: { total_rows: number; valid_rows: number; errors?: { row: number; message: string }[] },
) {
  await page.route(pattern, (route) =>
    route.fulfill(
      json({
        total_rows: response.total_rows,
        valid_rows: response.valid_rows,
        errors: response.errors ?? [],
        rows: [],
      }),
    ),
  );
}

async function mockUpload(
  page: Page,
  pattern: RegExp,
  response: { inserted: number; skipped?: number; errors?: unknown[] },
) {
  await page.route(pattern, (route) =>
    route.fulfill(
      json({
        inserted: response.inserted,
        skipped: response.skipped ?? 0,
        errors: response.errors ?? [],
      }),
    ),
  );
}

test('資産管理1種は選んだらそのまま保存し行の状態が更新される', async ({ page }) => {
  let saved = 0;
  let latest: string | undefined;
  await mockSessionAndLists(page, { assetbalance: 0 });
  await mockCsvKindStats(page, {
    counts: () => ({ assetbalance: saved }),
    latest: () => (latest ? { assetbalance: latest } : {}),
  });
  await mockPreview(page, /\/api\/v1\/asset-balance-import-validations$/, {
    total_rows: 2,
    valid_rows: 2,
  });
  await page.route(/\/api\/v1\/asset-balance-imports$/, (route) => {
    saved = 2;
    latest = new Date().toISOString();
    return route.fulfill(json({ inserted: 2, skipped: 0, errors: [] }));
  });
  await page.goto('/csv');
  await importCsvFile(page, 'assetbalance', path.join(fixtureDir(), 'assetbalance-base.csv'));

  await expect(rowStatus(page, 'assetbalance')).toContainText('最終取り込み', { timeout: 10000 });
  await expect(rowStatus(page, 'assetbalance')).toHaveAttribute('data-status', 'fresh');
  await expect(savedCount(page, 'assetbalance')).toContainText('2件');
});

test('取引明細1種は選んだらそのまま保存し行の状態が更新される', async ({ page }) => {
  let saved = 0;
  let latest: string | undefined;
  await mockSessionAndLists(page, { dividend: 0 });
  await mockCsvKindStats(page, {
    counts: () => ({ dividend: saved }),
    latest: () => (latest ? { dividend: latest } : {}),
  });
  await mockPreview(page, /\/api\/v1\/dividend-import-validations$/, {
    total_rows: 2,
    valid_rows: 2,
  });
  await page.route(/\/api\/v1\/dividend-imports$/, (route) => {
    saved = 2;
    latest = new Date().toISOString();
    return route.fulfill(json({ inserted: 2, skipped: 0, errors: [] }));
  });

  await page.goto('/csv');
  await importCsvFile(page, 'dividend', path.join(fixtureDir(), 'dividend-base.csv'));

  await expect(rowStatus(page, 'dividend')).toContainText('最終取り込み', { timeout: 10000 });
  await expect(savedCount(page, 'dividend')).toContainText('2件');
});

test('配当の取り込み後に同じ件数でも見出し・小計・合計と明細を更新する', async ({ page }) => {
  await mockSessionAndLists(page, { dividend: 1 });
  const original = {
    id: 'dividend-1', account: '特定', product: '国内株式', security_code: '9908',
    security_name: '架空リース', settlement_date: '2025-09-09', created_at: '2025-09-09T00:00:00Z',
    unit_price: 10, shares: 200, dividends_before_tax: 2000, taxes: 400, net_amount_received: 1600,
  };
  let dividend = original;
  await page.route(/\/dividends(?:\?.*)?$/, route => route.fulfill(json(paginated([dividend]))));
  await mockPreview(page, /\/dividend-import-validations$/, { total_rows: 1, valid_rows: 1 });
  await page.route(/\/dividend-imports$/, route => {
    dividend = {
      ...original, settlement_date: '2025-12-09', unit_price: 90,
      dividends_before_tax: 18000, taxes: 3656, net_amount_received: 14344,
    };
    return route.fulfill(json({ inserted: 1, skipped: 0, errors: [] }));
  });
  await page.goto('/receipts');
  const nav = page.getByRole('navigation', { name: 'メインナビゲーション' });
  const group = page.getByTestId('receipt-card-group');
  const header = group.locator('.list-group-header');
  await expect(header).toContainText(/2025年9月.*1,600/);
  await nav.getByRole('link', { name: 'CSV管理' }).click();
  await expect(savedCount(page, 'dividend')).toContainText('1件');
  const refresh = page.waitForResponse(/\/csv-kinds\/stats$/);
  await importCsvFile(page, 'dividend', path.join(fixtureDir(), 'dividend-base.csv'));
  await refresh;
  await nav.getByRole('link', { name: '取引明細' }).click();
  await expect(header).toContainText(/2025年12月.*14,344/);
  await expect(listTotal(page)).toContainText('14,344');
  await page.setViewportSize({ width: 390, height: 844 });
  await group.getByTestId('receipt-row-button').click();
  await expect(page.getByTestId('receipt-detail-dialog')).toContainText(/18,000.*3,656.*14,344/);
});

test('明細の初回保存後に統計の再取得が失敗しても旧件数を出さず削除確認を開ける', async ({ page }) => {
  await mockSessionAndLists(page, { dividend: 0 });
  await mockPreview(page, /\/api\/v1\/dividend-import-validations$/, {
    total_rows: 3, valid_rows: 3,
  });
  await mockUpload(page, /\/api\/v1\/dividend-imports$/, { inserted: 3 });
  await page.goto('/csv');
  const count = savedCount(page, 'dividend');
  await expect(count).toContainText(/0/);

  const stats = /\/api\/v1\/csv-kinds\/stats$/;
  await page.route(stats, route => route.fulfill(json({}, 400)));
  const file = path.resolve('../backend/tests/fixtures/rakuten/dividendlist.csv');
  const refresh = page.waitForResponse(stats);
  await importCsvFile(page, 'dividend', file);
  await (await refresh).finished();
  await expect(count).not.toContainText(/\d/);

  await mockUpload(page, /\/api\/v1\/dividend-imports$/, { inserted: 0, skipped: 3 });
  const retry = page.waitForResponse(stats);
  await importCsvFile(page, 'dividend', file);
  await (await retry).finished();
  await expect(count).not.toContainText(/\d/);
  await openCsvDelete(page, 'dividend');
});

test('分割取り込みの後続が400でも保存件数を伝え、一覧へ戻った時に取り直す', async ({ page }) => {
  await mockSessionAndLists(page, { dividend: 0 });
  let imports = 0;
  let refreshed = false;
  await page.route(/\/dividends(?:\?.*)?$/, route => {
    expect(route.request().headers()['x-expected-user-id']).toBe(USER.id);
    if (imports === 2) refreshed = true;
    return route.fulfill(json(paginated([])));
  });
  await page.route(/\/dividend-import-validations$/, route => {
    expect(route.request().headers()['x-expected-user-id']).toBe(USER.id);
    const rows = (route.request().postData() ?? '').split(/\r?\n/)
      .filter(line => line.startsWith('2026/'))
      .map(line => ({ security_name: line.split(',')[3] }));
    return route.fulfill(json({ total_rows: rows.length, valid_rows: rows.length, errors: [], rows }));
  });
  const message = '保存件数の上限を超えています';
  await page.route(/\/dividend-imports$/, route => {
    expect(route.request().headers()['x-expected-user-id']).toBe(USER.id);
    imports += 1;
    return route.fulfill(imports === 1
      ? json({ inserted: 497, skipped: 3, errors: [] })
      : json({ error: { message } }, 400));
  });
  await page.goto('/receipts');
  const nav = page.getByRole('navigation', { name: 'メインナビゲーション' });
  await nav.getByRole('link', { name: 'CSV管理' }).click();
  const chooser = await chooseCsvFile(page, 'dividend');
  const rows = Array.from({ length: 501 }, (_, i) => '2026/10/01,国内株式,特定,架空銘柄' + i);
  await chooser.setFiles({
    name: 'dividend.csv', mimeType: 'text/csv',
    buffer: Buffer.from(['入金日,商品,口座,銘柄', ...rows].join('\n')),
  });
  const row = csvRow(page, 'dividend');
  await row.getByTestId('status-detail').click();
  const detail = row.getByTestId('status-detail-content');
  await expect(detail).toContainText(message);
  expect.soft(await detail.textContent()).toContain('497');
  expect(refreshed).toBe(false);
  await nav.getByRole('link', { name: '取引明細' }).click();
  await expect.poll(() => refreshed).toBe(true);
});

test('分割保存のエラーは元の行番号で表示し、再取り込みの成功で消える', async ({ page }) => {
  const counts = { dividend: 40 };
  await mockSessionAndLists(page, counts);
  const chunks: number[] = [];
  await page.route(/\/api\/v1\/dividend-(?:import-validations|imports)$/, route => {
    const request = route.request();
    const lines = (request.postData() ?? '').split(/\r?\n/)
      .filter(line => line.includes('架空銘柄'));
    const errors = lines[1].includes('不正')
      ? [{ row: 2, message: lines[1].startsWith('不正') ? '入金日が不正です' : '数量が不正です' }]
      : [];
    if (request.url().endsWith('-validations')) {
      const rows = lines.filter(line => !line.includes('不正'))
        .map(line => ({ security_name: line.split(',')[3] }));
      return route.fulfill(json({ total_rows: lines.length, valid_rows: rows.length, errors, rows }));
    }
    chunks.push(lines.length);
    const skipped = errors.length ? 0 : lines.length - 1;
    const inserted = lines.length - skipped - errors.length;
    counts.dividend += inserted;
    return route.fulfill(json({ inserted, skipped, errors }));
  });

  const row = csvRow(page, 'dividend');
  const count = savedCount(page, 'dividend');
  const rows = Array.from({ length: 502 }, (_, i) => `2026/10/01,国内株式,特定,架空銘柄${i + 1},100`);
  const upload = (lines: string[]) => row.getByTestId('csv-file-input').setInputFiles({
    name: 'dividend.csv', mimeType: 'text/csv',
    buffer: Buffer.from(['入金日,商品,口座,銘柄,数量', ...lines].join('\n')),
  });
  await page.goto('/csv');
  await expect(count).toContainText('40件');
  const invalid = [...rows];
  invalid[1] = '2026/10/01,国内株式,特定,架空銘柄2,不正';
  invalid[501] = '不正,国内株式,特定,架空銘柄502,100';
  await upload(invalid);
  await expect(count).toContainText('540件');
  await expect(rowStatus(page, 'dividend')).toContainText(/一部失敗.*2件/);
  await row.getByTestId('status-detail').click();
  const detail = row.getByTestId('status-detail-content');
  await expect(detail).toContainText(/\b2行目.*数量が不正です/);
  await expect(detail).toContainText(/\b502行目.*入金日が不正です/);

  await upload(rows);
  await expect(count).toContainText('542件');
  expect(chunks).toEqual([500, 2, 500, 2]);
  await expect(row.getByTestId('status-detail')).toBeHidden();
  await expect(detail).toBeHidden();
});

test('初回の統計応答が取り込み後に届いても保存済み件数は戻らない', async ({ page }) => {
  await mockSessionAndLists(page, { dividend: 42 });
  let release!: () => void;
  const delayed = new Promise<void>(resolve => { release = resolve; });
  const stats = /\/api\/v1\/csv-kinds\/stats$/;
  await page.route(stats, async route => {
    await delayed;
    await route.fulfill(json({ kinds: [{ kind: 'dividend', label: '配当金', count: 0 }] }));
  }, { times: 1 });
  await mockPreview(page, /\/api\/v1\/dividend-import-validations$/, {
    total_rows: 3, valid_rows: 3,
  });
  await mockUpload(page, /\/api\/v1\/dividend-imports$/, { inserted: 3 });

  const initial = page.waitForRequest(stats);
  await page.goto('/csv');
  const request = await initial;
  await importCsvFile(page, 'dividend', path.join(fixtureDir(), 'dividend-base.csv'));
  await expect(savedCount(page, 'dividend')).toContainText('42件');
  release();
  await (await request.response())?.finished();
  await page.evaluate(() => new Promise<void>(resolve => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  await expect(savedCount(page, 'dividend')).toContainText('42件');
});

test('統計の応答待ちに別のCSVがスキップされても保存済み件数を反映する', async ({ page }) => {
  const counts = { dividend: 40 };
  await mockSessionAndLists(page, counts);
  await mockPreview(page, /\/api\/v1\/dividend-import-validations$/, {
    total_rows: 3, valid_rows: 3,
  });
  await mockUpload(page, /\/api\/v1\/dividend-imports$/, { inserted: 3 });
  await mockPreview(page, /\/api\/v1\/asset-balance-import-validations$/, {
    total_rows: 2, valid_rows: 0,
  });
  await page.goto('/csv');
  await expect(savedCount(page, 'dividend')).toContainText('40件');
  counts.dividend += 3;
  let release!: () => void;
  const delayed = new Promise<void>(resolve => { release = resolve; });
  const stats = /\/api\/v1\/csv-kinds\/stats$/;
  await page.route(stats, async route => {
    await delayed;
    await route.fallback();
  }, { times: 1 });
  const pending = page.waitForRequest(stats);
  await importCsvFile(page, 'dividend', path.join(fixtureDir(), 'dividend-base.csv'));
  await pending;
  await expect(savedCount(page, 'dividend')).not.toContainText(/\d/);
  await importCsvFile(page, 'assetbalance', path.join(fixtureDir(), 'assetbalance-base.csv'));
  await expect(rowStatus(page, 'assetbalance')).toHaveAttribute('data-status', 'skipped');
  release();
  await expect(savedCount(page, 'dividend')).toContainText('43件');
});

test('読み出し拒否と見出しだけのCSVを区別し、同じ種類を選び直して保存できる', async ({ page }) => {
  const counts = { dividend: 0 };
  await mockSessionAndLists(page, counts);
  const calls: string[] = [];
  await page.route(/\/dividend-import-validations$/, route => {
    calls.push('preview');
    return route.fulfill(json({ total_rows: 2, valid_rows: 2, errors: [], rows: [] }));
  });
  await page.route(/\/dividend-imports$/, route => {
    calls.push('save');
    counts.dividend = 2;
    return route.fulfill(json({ inserted: 2, skipped: 0, errors: [] }));
  });
  await page.goto('/csv');
  await page.evaluate(() => {
    const read = File.prototype.arrayBuffer;
    File.prototype.arrayBuffer = async function () {
      File.prototype.arrayBuffer = read;
      throw new DOMException('denied', 'NotReadableError');
    };
  });
  const file = path.join(fixtureDir(), 'dividend-base.csv');
  const status = rowStatus(page, 'dividend');
  await importCsvFile(page, 'dividend', file);
  await expect(status).toHaveAttribute('data-status', 'failed');
  await expect(status).toContainText(/読み込め.*選んで/);
  expect(calls).toEqual([]);

  const chooser = await chooseCsvFile(page, 'dividend');
  await chooser.setFiles({
    name: 'header.csv', mimeType: 'text/csv', buffer: Buffer.from('入金日,商品,口座,銘柄\n'),
  });
  await expect(status).toHaveAttribute('data-status', 'skipped');
  await expect(status).toContainText(/データ行/);
  expect(calls).toEqual([]);

  await importCsvFile(page, 'dividend', file);
  await expect(savedCount(page, 'dividend')).toContainText('2件');
  expect(calls).toEqual(['preview', 'save']);
});

for (const action of ['キャンセル', 'ログアウト']) {
  test(`${action}後に届いた読み出し拒否で次の取り込み結果を上書きしない`, async ({ page, context }) => {
    await mockSessionAndLists(page, { dividend: 0 });
    await page.goto('/csv');
    await page.evaluate(() => {
      const read = File.prototype.arrayBuffer;
      File.prototype.arrayBuffer = function () {
        File.prototype.arrayBuffer = read;
        return new Promise<ArrayBuffer>((_, reject) => {
          window.addEventListener('reject-read', () => reject(new DOMException()), { once: true });
        });
      };
    });
    await importCsvFile(page, 'dividend', path.join(fixtureDir(), 'dividend-base.csv'));
    if (action === 'キャンセル') {
      await page.getByTestId('csv-fetch-button').click();
      await expect(page.getByTestId('csv-sync-cancelled')).toBeVisible();
    } else {
      await page.getByRole('button', { name: 'メニュー' }).click();
      await page.getByTestId('logout').click();
      await expect(page).toHaveURL(/\/login/);
      const other = await context.newPage();
      await mockSessionAndLists(other, { dividend: 0 });
      await other.goto('/csv');
      await expect(page).toHaveURL(/\/csv$/);
    }
    const chooser = await chooseCsvFile(page, 'dividend');
    await chooser.setFiles({ name: 'empty.csv', mimeType: 'text/csv', buffer: Buffer.alloc(0) });
    const status = rowStatus(page, 'dividend');
    await expect(status).toHaveAttribute('data-status', 'skipped');
    await page.evaluate(() => window.dispatchEvent(new Event('reject-read')));
    await expect(status).toHaveAttribute('data-status', 'skipped');
  });
}

test('見出しがないCSVの先頭にある値を失敗理由に含めない', async ({ page }) => {
  await mockSessionAndLists(page, { assetbalance: 12 });
  await page.goto('/csv');
  const row = csvRow(page, 'assetbalance');
  await row.getByTestId('csv-file-input').setInputFiles({
    name: 'balance.csv', mimeType: 'text/csv',
    buffer: Buffer.from('9901,架空非表示銘柄,100\n9902,架空商事,200'),
  });
  await row.getByTestId('status-detail').click();
  const detail = row.getByTestId('status-detail-content');
  await expect(detail).toBeVisible();
  expect(await detail.innerText()).not.toContain('架空非表示銘柄');
});

test('全件置換で行エラーがあれば保存せず理由を行に出す', async ({ page }) => {
  await mockSessionAndLists(page, { assetbalance: 12 });
  await mockPreview(page, /\/api\/v1\/asset-balance-import-validations$/, {
    total_rows: 8,
    valid_rows: 7,
    errors: [{ row: 8, message: '保有数量が数値ではありません' }],
  });
  let uploaded = false;
  await page.route(/\/api\/v1\/asset-balance-imports$/, (route) => {
    uploaded = true;
    return route.fulfill(json({ inserted: 0, skipped: 0, errors: [] }));
  });

  await page.goto('/csv');
  await importCsvFile(page, 'assetbalance', path.join(fixtureDir(), 'assetbalance-base.csv'));

  const row = csvRow(page, 'assetbalance');
  await expect(rowStatus(page, 'assetbalance')).toHaveAttribute('data-status', 'skipped');
  await expect(savedCount(page, 'assetbalance')).toContainText('12件');
  expect(uploaded).toBe(false);
  const detail = row.getByTestId('status-detail-content');
  await expect(detail).toBeHidden();
  const toggle = row.getByTestId('status-detail');
  expect(await toggle.count()).toBe(1);
  await toggle.click();
  await expect(detail).toContainText(/8行目.*保有数量が数値ではありません/);
  await toggle.click();
  await expect(detail).toBeHidden();
});

test('件数激減は確認を出してはい・いいえで分岐する', async ({ page }) => {
  const counts = { assetbalance: 1 };
  await mockSessionAndLists(page, counts);
  await mockPreview(page, /\/api\/v1\/asset-balance-import-validations$/, {
    total_rows: 10,
    valid_rows: 10,
  });
  await mockUpload(page, /\/api\/v1\/asset-balance-imports$/, { inserted: 10 });

  await page.goto('/csv');
  await expect(savedCount(page, 'assetbalance')).toContainText('1');
  counts.assetbalance = 100;
  await importCsvFile(page, 'assetbalance', path.join(fixtureDir(), 'assetbalance-base.csv'));

  const confirm = page.getByTestId('csv-sync-confirm');
  await expect(confirm).toBeVisible({ timeout: 10000 });
  await expect(rowStatus(page, 'assetbalance')).toContainText('確認待ち');

  // いいえ → 取り込まず理由を行に出す
  await page.getByTestId('csv-sync-confirm-no').click();
  await expect(csvRow(page, 'assetbalance')).toContainText('取り込まなかった', {
    timeout: 10000,
  });
  await expect(confirm).toBeHidden();
});

test('ファイル選択のキャンセルは何も出さない', async ({ page }) => {
  await mockSessionAndLists(page, { dividend: 0 });

  await page.goto('/csv');
  await expect(csvRow(page, 'dividend')).toContainText('保存データがありません');

  const chooser = await chooseCsvFile(page, 'dividend');
  await chooser.setFiles([]);

  await expect(savedCount(page, 'dividend')).toContainText('0件');
  await expect(csvRow(page, 'dividend')).toContainText('保存データがありません');
});
