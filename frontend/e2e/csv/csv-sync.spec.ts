import { Page } from '@playwright/test';
import * as path from 'node:path';
import { expect, test, json, paginated } from '../support/test';
import { type CsvKindParam, csvRow, mockCsvKindStats, openCsvDelete, openCsvMenu, savedCount } from '../support/csv-page';

/**
 * 「CSV 最新取得」ボタンの E2E。拡張機能は window.chrome をモックして、
 * メッセージの行き来と自動取り込みだけを確かめる(楽天証券・拡張機能の実物は使わない)。
 */

const USER = {
  id: '00000000-0000-0000-0000-000000000002',
  email: 'test@example.com',
  name: 'テストユーザー',
};

// CSV の中身が画面に漏れていないことを確かめるための目印
const SECRET_MARK = 'ひみつ銘柄マーカー';

async function mockSession(page: Page, loggedIn = true) {
  await page.route(/\/api\/v1\/session$/, (route) =>
    route.fulfill(
      loggedIn
        ? json(USER)
        : { status: 401, contentType: 'application/json', body: '{"message":"unauthorized"}' },
    ),
  );
}

// 拡張機能の chrome.runtime.connect を仕込む。state に emit で好きな応答を流せる。
// 実物と同じく connect ごとに別 port を返す(再実行で破棄済みのリスナーを呼ばない)
async function mockExtension(page: Page) {
  await page.addInitScript(() => {
    const state = {
      ids: [] as string[],
      requests: [] as { type?: string; kinds?: string[] }[],
      disconnects: 0,
      emit: (_message: unknown) => {},
    };
    const ports: { listeners: ((message: unknown) => void)[] }[] = [];
    state.emit = (message) =>
      ports.forEach((port) => port.listeners.forEach((fn) => fn(message)));
    (window as unknown as { __csvSyncMock: typeof state }).__csvSyncMock = state;
    (window as unknown as { chrome: unknown }).chrome = {
      runtime: {
        connect: (id: string) => {
          state.ids.push(id);
          const port = { listeners: [] as ((message: unknown) => void)[] };
          ports.push(port);
          return {
            onMessage: {
              addListener: (fn: (message: unknown) => void) => {
                port.listeners.push(fn);
              },
            },
            onDisconnect: { addListener: (_fn: (p: unknown) => void) => {} },
            postMessage: (message: { type?: string; kinds?: string[] }) => {
              state.requests.push(message);
            },
            disconnect: () => {
              state.disconnects += 1;
              port.listeners = [];
            },
          };
        },
      },
    };
  });
}

async function emitMessage(page: Page, message: unknown) {
  await page.evaluate(
    (m) => (window as unknown as { __csvSyncMock: { emit: (x: unknown) => void } }).__csvSyncMock.emit(m),
    message,
  );
}

interface SyncKind {
  kind: CsvKindParam;
  csv: string;
  listPath: RegExp;
  previewPath: RegExp;
  importPath: RegExp;
  // 取り込み後に一覧 API が返す行(表の更新を確かめる目印の名前を含む)
  row: Record<string, unknown>;
}

// 受け取る CSV は安全装置が通す形式(必須列あり・データ行あり)。中身に SECRET_MARK を埋めて
// 画面に出ないことも確かめる(一覧 API が返すのは別の目印行で、CSV 本文ではない)
const SYNC_KINDS: SyncKind[] = [
  {
    kind: 'assetbalance',
    csv: `銘柄コード,銘柄名,保有数量［株］\n9901,${SECRET_MARK},100\n`,
    listPath: /\/api\/v1\/asset-balances(?:\?.*)?$/,
    previewPath: /\/api\/v1\/asset-balance-import-validations$/,
    importPath: /\/api\/v1\/asset-balance-imports$/,
    row: {
      security_code: '9901',
      security_name: '架空同期銘柄',
      account: '特定',
      shares: 100,
      average_purchase_price: 1000,
      total_purchase_amount: 100000,
      current_price: 1100,
      daily_change: 10,
      price_as_of: '2026-10-23',
      prev_close: 1090,
    },
  },
  {
    kind: 'fundbalance',
    csv: `投資信託種別,口座区分,ファンド,保有数量［口］\n投資信託,特定,${SECRET_MARK},100\n`,
    listPath: /\/api\/v1\/fund-balances(?:\?.*)?$/,
    previewPath: /\/api\/v1\/fund-balance-import-validations$/,
    importPath: /\/api\/v1\/fund-balance-imports$/,
    row: {
      fund_name: '架空同期ファンド',
      account: '特定',
      dividends_course: '再投資型',
      shares: 100,
      average_purchase_price: 1000,
      total_purchase_amount: 100000,
      base_price: 1100,
      base_price_day_change: 10,
      base_price_month_change: null,
      market_value: 110000,
      profit_loss: 10000,
      profit_loss_rate: 10,
      total_return: 10000,
      price_as_of: '2026-10-23',
      price_source: 'csv',
    },
  },
  {
    kind: 'dividend',
    csv: `入金日,商品,口座,銘柄\n2026/10/01,国内株式,特定,${SECRET_MARK}\n`,
    listPath: /\/api\/v1\/dividends(?:\?.*)?$/,
    previewPath: /\/api\/v1\/dividend-import-validations$/,
    importPath: /\/api\/v1\/dividend-imports$/,
    row: {
      settlement_date: '2026-10-01',
      product: '国内株式',
      account: '特定・一般',
      security_code: '9903',
      security_name: '架空同期配当',
      unit_price: 10,
      shares: 100,
      dividends_before_tax: 1000,
      taxes: 203,
      net_amount_received: 797,
    },
  },
  {
    kind: 'domesticstock',
    csv: `約定日,受渡日,銘柄コード,口座\n2026/10/01,2026/10/03,${SECRET_MARK},特定\n`,
    listPath: /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/,
    previewPath: /\/api\/v1\/domestic-stock-import-validations$/,
    importPath: /\/api\/v1\/domestic-stock-imports$/,
    row: {
      trade_date: '2026-10-01',
      settlement_date: '2026-10-03',
      security_code: '9904',
      security_name: '架空同期売買',
      account: '特定',
      shares: 100,
      asked_price: 1000,
      proceeds: 100000,
      purchase_price: 950,
      realized_profit_and_loss: 5000,
      taxes: 1015,
      realized_profit_and_loss_after_tax: 3985,
    },
  },
  {
    kind: 'mutualfund',
    csv: `約定日,受渡日,ファンド名,口座\n2026/10/01,2026/10/03,${SECRET_MARK},特定\n`,
    listPath: /\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/,
    previewPath: /\/api\/v1\/mutual-fund-import-validations$/,
    importPath: /\/api\/v1\/mutual-fund-imports$/,
    row: {
      trade_date: '2026-10-01',
      settlement_date: '2026-10-03',
      fund_name: '架空同期投信',
      dividends: '再投資型',
      account: '特定',
      shares: 100,
      exchange_rate: 0,
      cancellation_unit_price_yen: 1000,
      cancellation_amount_yen: 100000,
      average_acquisition_price_yen: 900,
      realized_profit_and_loss: 10000,
      taxes: 2031,
      realized_profit_and_loss_after_tax: 7969,
    },
  },
];

function emitAllCsvs(page: Page) {
  return emitMessage(page, {
    type: 'result',
    csvs: SYNC_KINDS.map(({ kind, csv }) => ({
      kind,
      content: csv,
      fetchedAt: new Date().toISOString(),
      fileRemoved: true,
    })),
    failures: [],
  });
}

// 取り込み経路の API モック。import が来た種類の行を db に積み、一覧 API は db を返す。
// assetSavedTotal を渡すと保有残高の保存済み件数をあらかじめ持つ状態にする(激減確認用)。
// heldPreview を渡すとその種類の preview 応答を gate が解くまで保留する(応答待ち中の
// リセットを再現するため)
async function mockSyncApis(
  page: Page,
  options: {
    assetSavedTotal?: number;
    heldPreview?: { kind: string; gate: Promise<void> };
    // その種類の最初の import POST だけを gate が解くまで保留する(分割送信の途中を再現するため)
    heldImport?: { kind: string; gate: Promise<void> };
  } = {},
) {
  let seq = 0;
  const asDbRow = (row: Record<string, unknown>) => {
    seq += 1;
    return {
      id: `00000000-0000-0000-0000-${String(seq).padStart(12, '0')}`,
      ...row,
      created_at: '2026-10-01T00:00:00Z',
    };
  };
  const db = new Map<string, unknown[]>(SYNC_KINDS.map(({ kind }) => [kind, []]));
  if (options.assetSavedTotal) {
    db.set(
      'assetbalance',
      Array.from({ length: options.assetSavedTotal }, (_, i) =>
        asDbRow({
          ...SYNC_KINDS[0].row,
          security_code: `98${String(i).padStart(2, '0')}`,
        }),
      ),
    );
  }
  const calls = { preview: [] as string[], import: [] as string[], list: [] as string[] };

  for (const fixture of SYNC_KINDS) {
    await page.route(fixture.listPath, (route) => {
      calls.list.push(fixture.kind);
      const data = db.get(fixture.kind) ?? [];
      return route.fulfill(json(paginated(data)));
    });
    await page.route(fixture.previewPath, async (route) => {
      calls.preview.push(fixture.kind);
      if (options.heldPreview?.kind === fixture.kind) {
        await options.heldPreview.gate;
      }
      return route.fulfill(json({ total_rows: 1, valid_rows: 1, errors: [], rows: [] }));
    });
    let importHeld = false;
    await page.route(fixture.importPath, async (route) => {
      calls.import.push(fixture.kind);
      if (options.heldImport?.kind === fixture.kind && !importHeld) {
        importHeld = true;
        await options.heldImport.gate;
      }
      const rows = db.get(fixture.kind);
      if (rows) rows.push(asDbRow(fixture.row));
      return route.fulfill(json({ inserted: 1, skipped: 0, errors: [] }));
    });
  }
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
  await mockCsvKindStats(page, {
    counts: () => Object.fromEntries(SYNC_KINDS.map(({ kind }) => [kind, db.get(kind)?.length])),
    latest: () => Object.fromEntries(calls.import.map(kind => [kind, '2026-10-23T00:00:00Z'])),
  });
  return calls;
}

async function emitFailureResult(page: Page) {
  await emitMessage(page, {
    type: 'result',
    csvs: [],
    failures: [
      {
        kind: 'dividend',
        reason: 'ファイルへのアクセスが許可されていません',
        code: 'file-access-disabled',
      },
    ],
  });
}

for (const { kind, listPath, row } of SYNC_KINDS) {
  test(`${kind} の削除確認は最新の件数と期間を使い、再取得失敗時は確定できない`, async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    const date = 'price_as_of' in row ? 'price_as_of' : 'trade_date' in row ? 'trade_date' : 'settlement_date';
    const rows = ['特定', '一般'].map((account, i) => ({
      ...row, account, [date]: `2026-10-2${i + 1}`,
      id: `00000000-0000-0000-0000-00000000000${i}`, created_at: '2026-10-22T00:00:00Z',
    }));
    let count = 1;
    let failed = false;
    let deletes = 0;
    await page.route(listPath, route => {
      if (route.request().method() === 'DELETE') {
        deletes++;
        return route.fulfill(json({}));
      }
      return route.fulfill(failed ? json({}, 400) : json(paginated(rows.slice(0, count))));
    });
    await page.route(/\/csv-kinds\/stats$/, route => route.fulfill(failed ? json({}, 400) : json({
      kinds: [{ kind, label: kind, count, date_from: '2026-10-21', date_to: `2026-10-2${count}` }],
    })));
    await page.goto('/csv');
    await expect(savedCount(page, kind)).toContainText('1件');
    count = 2;
    await openCsvDelete(page, kind);
    const dialog = page.getByRole('dialog');
    const confirm = dialog.getByRole('button', { name: /削除/ });
    await expect(confirm).toBeEnabled();
    await expect(dialog.getByText(/2件/)).toHaveCount(1);
    await expect(dialog).toContainText(/10\/21.*10\/22/);
    await dialog.getByRole('button', { name: 'キャンセル' }).click();
    failed = true;
    await openCsvDelete(page, kind);
    await expect(dialog.getByRole('alert')).toBeVisible();
    await expect(confirm).toBeDisabled();
    await expect(dialog).not.toContainText(/\d+件/);
    expect(deletes).toBe(0);
  });

  test(`${kind} の削除確認を開き直したら前の統計が遅れても0件を上書きせず、一覧を取り直さない`, async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    const { promise: gate, resolve: release } = Promise.withResolvers<void>();
    let requests = 0;
    const stats = /\/csv-kinds\/stats$/;
    await page.route(stats, async route => {
      const request = ++requests;
      if (request === 2) await gate;
      const count = request === 3 ? 0 : 3;
      await route.fulfill(json({ kinds: [{ kind, label: kind, count }] }));
    });
    await page.goto('/csv');
    await expect(savedCount(page, kind)).toContainText('3件');
    await page.waitForLoadState('networkidle');
    expect(calls.list).toEqual([]);
    await openCsvDelete(page, kind);
    const dialog = page.getByRole('dialog');
    const confirm = dialog.getByRole('button', { name: /削除/ });
    await expect.poll(() => requests).toBe(2);
    await expect(confirm).toBeDisabled();
    await expect(dialog).not.toContainText(/\d+件/);
    await dialog.getByRole('button', { name: 'キャンセル' }).click();
    await openCsvDelete(page, kind);
    await expect(savedCount(page, kind)).toContainText('0件');
    const late = page.waitForResponse(stats);
    release();
    await (await late).finished();
    await expect(confirm).toBeDisabled();
    await expect(dialog).toContainText('0件');
    await expect(savedCount(page, kind)).toContainText('0件');
    expect(calls.list).toEqual([]);
  });
}

test.describe('CSV 最新取得', () => {
  test('5種類の保存直後は置換分だけ件数を出し、統計が届いたら種類ごとに総件数を反映する', async ({ page }) => {
    await mockSession(page);
    await mockExtension(page);
    const calls = await mockSyncApis(page);
    const { promise: gate, resolve: release } = Promise.withResolvers<void>();
    await page.route(/\/csv-kinds\/stats$/, async route => {
      const saved = calls.import.length === SYNC_KINDS.length;
      if (saved) await gate;
      const kinds = SYNC_KINDS.map(({ kind }, i) => ({
        kind, label: kind, count: saved ? i + 11 : 2,
      })).reverse();
      await route.fulfill(json({ kinds }));
    });
    await page.goto('/csv');
    await expect(savedCount(page, 'dividend')).toContainText('2');
    await page.getByTestId('csv-fetch-button').click();
    await emitAllCsvs(page);
    await expect.poll(() => calls.import.length).toBe(SYNC_KINDS.length);
    for (const { kind } of SYNC_KINDS.slice(0, 2)) {
      await expect(savedCount(page, kind)).toContainText('1');
    }
    for (const { kind } of SYNC_KINDS.slice(2)) {
      await expect(savedCount(page, kind)).not.toContainText(/\d/);
    }
    release();
    for (const [i, { kind }] of SYNC_KINDS.entries()) {
      await expect(savedCount(page, kind)).toContainText(String(i + 11));
    }
  });

  test('残高の全置換前に最新の統計を確認し、件数が取れなければ一覧も保存も呼ばない', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await mockCsvKindStats(page, { counts: () => ({ assetbalance: 1 }) });
    await page.goto('/csv');
    await expect(savedCount(page, 'assetbalance')).toContainText('1');
    await page.route(/\/csv-kinds\/stats$/, route => route.fulfill(json({ kinds: [] })));
    await csvRow(page, 'assetbalance').getByTestId('csv-file-input').setInputFiles({
      name: 'balance.csv', mimeType: 'text/csv', buffer: Buffer.from(SYNC_KINDS[0].csv),
    });
    await expect.poll(() => calls.preview.length).toBe(1);
    await expect(csvRow(page, 'assetbalance').getByTestId('csv-file-input')).toBeEnabled();
    expect(calls.import).toEqual([]);
    expect(calls.list).toEqual([]);
  });

  test('CSV管理: 統計未取得なら全置換の残高だけ保存済み件数を表示する', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await mockExtension(page);

    await page.route(/\/csv-kinds\/stats$/, route =>
      calls.import.length === SYNC_KINDS.length ? route.fulfill(json({}, 400)) : route.fallback(),
    );

    await page.goto('/csv');
    const button = page.getByTestId('csv-fetch-button');
    await button.click();
    const request = await page.evaluate(
      () => (window as unknown as { __csvSyncMock: { requests: unknown[] } }).__csvSyncMock.requests[0],
    );
    expect(request).toMatchObject({
      type: 'fetchLatestCsv',
      kinds: ['assetbalance', 'fundbalance', 'dividend', 'domesticstock', 'mutualfund'],
    });
    await expect(button).toBeEnabled();
    await expect(button).toContainText('キャンセル');

    await emitAllCsvs(page);

    await expect(button).not.toContainText('キャンセル');
    for (const { kind } of SYNC_KINDS) {
      await expect(csvRow(page, kind)).toContainText(/最終取り込み \d{4}\/\d{2}\/\d{2} \d{2}:\d{2}/);
    }
    for (const kind of ['assetbalance', 'fundbalance'] as const) {
      await expect(savedCount(page, kind)).toContainText('1');
    }
    for (const kind of ['dividend', 'domesticstock', 'mutualfund'] as const) {
      await expect(savedCount(page, kind)).not.toContainText(/\d/);
    }
    await expect(page.getByTestId('csv-sync-kinds')).toHaveCount(0);
    await expect(page.getByText('5種類を更新しました')).toHaveCount(0);
    for (const { kind } of SYNC_KINDS) {
      expect(calls.preview.filter((k) => k === kind)).toHaveLength(1);
      expect(calls.import.filter((k) => k === kind)).toHaveLength(1);
    }
    // CSV の中身(個人情報)は表示しない
    await expect(page.getByText(SECRET_MARK)).toHaveCount(0);
    await expect(button).toBeEnabled();

    expect(calls.list).toEqual([]);
    await page.goto('/receipts');
    await expect(page.getByText('架空同期配当').first()).toBeVisible();
    await page.goto('/assetbalance');
    await expect(page.getByText('架空同期銘柄').first()).toBeVisible();
    await page.getByRole('tab', { name: '投資信託' }).click();
    await expect(page.getByText('架空同期ファンド').first()).toBeVisible();
  });

  test('実行中にキャンセルを押すと取得前に戻って中止の案内が出る', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockExtension(page);
    await page.goto('/csv');
    const button = page.getByTestId('csv-fetch-button');
    await button.click();
    await expect(button).toContainText('キャンセル');
    await button.click();
    await expect(page.getByTestId('csv-sync-cancelled')).toContainText('取得を中止しました');
    await expect(button).toContainText('すべて取得');
    await expect(button).toBeEnabled();
    const disconnects = await page.evaluate(
      () => (window as unknown as { __csvSyncMock: { disconnects: number } }).__csvSyncMock.disconnects,
    );
    expect(disconnects).toBeGreaterThanOrEqual(1);
  });

  test('キャンセルのあとにすぐ「すべて取得」を押すと新しい取得が始まる', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockExtension(page);
    await page.goto('/csv');
    const button = page.getByTestId('csv-fetch-button');
    await button.click();
    await expect(button).toContainText('キャンセル');
    await button.click();
    await expect(page.getByTestId('csv-sync-cancelled')).toContainText('取得を中止しました');
    await expect(button).toContainText('すべて取得');
    await expect(button).toBeEnabled();
    await button.click();
    await expect(button).toContainText('キャンセル');
    const mock = await page.evaluate(
      () =>
        (
          window as unknown as {
            __csvSyncMock: { requests: unknown[]; ids: string[] };
          }
        ).__csvSyncMock,
    );
    expect(mock.requests).toHaveLength(2);
    expect(mock.requests[1]).toMatchObject({ type: 'fetchLatestCsv' });
    // 切断済みポートの使い回しでは ids が増えない
    expect(mock.ids).toHaveLength(2);
  });

  test('件数が半分未満に減る種類は確認を出し、「いいえ」でその種類だけ取り込まない', async ({
    page,
  }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page, { assetSavedTotal: 10 });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitAllCsvs(page);

    // 保有残高だけ 10件→1件 で確認が出て、後続の種類は回答を待って止まる
    const confirm = page.getByTestId('csv-sync-confirm');
    await expect(confirm).toBeVisible();
    await expect(confirm).toContainText('件数が大きく減っています');
    expect(calls.import).toEqual([]);

    // 確認待ちの間も実行中のままで、キャンセルできる
    await expect(page.getByTestId('csv-fetch-button')).toBeEnabled();
    await expect(page.getByTestId('csv-fetch-button')).toContainText('キャンセル');

    await page.getByTestId('csv-sync-confirm-no').click();
    await expect(confirm).toHaveCount(0);
    await expect(csvRow(page, 'assetbalance')).toContainText('取り込まなかった');
    // 残りの種類は続けて取り込む
    for (const { kind } of SYNC_KINDS.slice(1)) {
      await expect(csvRow(page, kind)).toContainText(/最終取り込み \d{4}\/\d{2}\/\d{2} \d{2}:\d{2}/);
    }
    expect(calls.import).not.toContain('assetbalance');
  });

  test('激減の確認で「はい」を選ぶと件数判定を飛ばして取り込む', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page, { assetSavedTotal: 10 });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitAllCsvs(page);

    await page.getByTestId('csv-sync-confirm').waitFor();
    await page.getByTestId('csv-sync-confirm-yes').click();
    for (const { kind } of SYNC_KINDS) {
      await expect(csvRow(page, kind)).toContainText(/最終取り込み \d{4}\/\d{2}\/\d{2} \d{2}:\d{2}/);
    }
    expect(calls.import).toContain('assetbalance');
  });

  test('ファイル読み込み中に中止して再実行すると旧ファイルの検証を送らない', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await page.goto('/csv');
    await page.evaluate(() => {
      const read = File.prototype.arrayBuffer;
      File.prototype.arrayBuffer = async function () {
        if (this.name === 'old.csv') {
          await new Promise<void>((resolve) => {
            window.addEventListener('resume-read', () => resolve(), { once: true });
          });
        }
        return read.call(this);
      };
    });
    const file = csvRow(page, 'assetbalance').getByTestId('csv-file-input');
    const data = { mimeType: 'text/csv', buffer: Buffer.from(SYNC_KINDS[0].csv) };
    await file.setInputFiles({ name: 'old.csv', ...data });
    await page.getByTestId('csv-fetch-button').click();
    await expect(page.getByTestId('csv-sync-cancelled')).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('resume-read')));
    await file.setInputFiles({ name: 'new.csv', ...data });
    await expect.poll(() => calls.import).toEqual(['assetbalance']);
    expect(calls.preview).toEqual(['assetbalance']);
  });

  test('分割検証中にキャンセルすると次の検証も保存も送らず、削除を再開できる', async ({ page }) => {
    await mockSession(page);
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const calls = await mockSyncApis(page, { heldPreview: { kind: 'dividend', gate } });
    await mockCsvKindStats(page, { counts: () => ({ dividend: 3 }) });
    await page.goto('/csv');
    const csv = SYNC_KINDS[2].csv + Array.from({ length: 500 }, (_, i) =>
      '2026/10/01,国内株式,特定,架空配当' + i).join('\n');
    await csvRow(page, 'dividend').getByTestId('csv-file-input').setInputFiles({
      name: 'dividend.csv', mimeType: 'text/csv', buffer: Buffer.from(csv),
    });
    await expect.poll(() => calls.preview.length).toBe(1);
    await page.getByTestId('csv-fetch-button').click();
    await expect(page.getByTestId('csv-sync-cancelled')).toBeVisible();
    await expect(csvRow(page, 'dividend').getByTestId('csv-file-input')).toBeEnabled();
    const response = page.waitForResponse(SYNC_KINDS[2].previewPath);
    release();
    await (await response).finished();
    await openCsvMenu(page, 'dividend');
    await expect(page.getByRole('button', { name: '削除', exact: true })).toBeEnabled();
    expect(calls.preview).toEqual(['dividend']);
    expect(calls.import).toEqual([]);
  });

  test('配当CSVの保存中にホームを開いても保存後に今年・前年と最近の入金が更新される', async ({ page }) => {
    await mockSession(page);
    const { promise: gate, resolve: save } = Promise.withResolvers<void>();
    const calls = await mockSyncApis(page, { heldImport: { kind: 'dividend', gate } });
    const fixture = SYNC_KINDS[2];
    await page.goto('/csv');
    await csvRow(page, 'dividend').getByTestId('csv-file-input').setInputFiles({
      name: 'dividend.csv', mimeType: 'text/csv', buffer: Buffer.from(fixture.csv),
    });
    await expect.poll(() => calls.import).toEqual(['dividend']);
    await page.locator('a[href="/"]:visible').first().click();
    await expect(page.getByTestId('home-recent-card').getByTestId('empty-state')).toBeVisible();
    const card = page.getByTestId('home-dividend-card');
    await expect(card).toContainText(/0/);
    const year = new Date().getFullYear();
    const years: (string | null)[] = [];
    await page.route(fixture.listPath, route => {
      years.push(new URL(route.request().url()).searchParams.get('year'));
      return route.fallback();
    });
    save();
    await expect(page.getByTestId('home-recent-list')).toContainText(String(fixture.row.security_name));
    await expect(card).toContainText(String(fixture.row.net_amount_received));
    expect(years).toEqual(expect.arrayContaining([String(year), String(year - 1), null]));
  });

  test('保存中に中止した種類だけ再操作を止め、別の取得中でも応答後に件数を更新する', async ({ page }) => {
    await mockSession(page);
    await mockExtension(page);
    const { promise: gate, resolve: release } = Promise.withResolvers<void>();
    const calls = await mockSyncApis(page, {
      assetSavedTotal: 1, heldImport: { kind: 'assetbalance', gate },
    });
    let count = 1;
    await mockCsvKindStats(page, { counts: () => ({ assetbalance: count, dividend: 3 }) });
    await page.goto('/csv');
    await expect(savedCount(page, 'assetbalance')).toContainText('1');
    const file = csvRow(page, 'assetbalance').getByTestId('csv-file-input');
    await file.setInputFiles({
      name: 'balance.csv', mimeType: 'text/csv', buffer: Buffer.from(SYNC_KINDS[0].csv),
    });
    await expect.poll(() => calls.import.length).toBe(1);
    const fetch = page.getByTestId('csv-fetch-button');
    await expect(file).toBeDisabled();
    await openCsvMenu(page, 'dividend');
    await expect(page.getByRole('button', { name: 'ファイルから取り込み' })).toBeDisabled();
    await expect(csvRow(page, 'dividend').getByTestId('csv-file-input')).toBeDisabled();
    await page.keyboard.press('Escape');
    const stats = page.waitForResponse(/\/csv-kinds\/stats$/);
    await fetch.click();
    await (await stats).finished();
    await expect(fetch).toBeDisabled();
    await expect(file).toBeDisabled();
    const refetch = page.getByRole('button', { name: '楽天証券から再取得' });
    const remove = page.getByRole('button', { name: '削除', exact: true });
    await openCsvMenu(page, 'assetbalance');
    await expect(refetch).toBeDisabled();
    await expect(remove).toBeDisabled();
    await page.keyboard.press('Escape');
    await openCsvMenu(page, 'dividend');
    await expect(remove).toBeEnabled();
    await refetch.click();
    await expect(page.getByTestId('csv-sync-cancelled')).toHaveCount(0);
    calls.list.length = 0;
    count = 2;
    release();
    await expect(savedCount(page, 'assetbalance')).toContainText('2');
    expect(calls.list).toEqual([]);
    await expect(file).toBeDisabled();
    await openCsvMenu(page, 'assetbalance');
    await expect(remove).toBeEnabled();
    await page.keyboard.press('Escape');
    await fetch.click();
    await expect(file).toBeEnabled();
  });

  test('保存の確認中にCSV管理を離れると件数だけ取り直し、前の案内を出さない', async ({ page }) => {
    await mockSession(page);
    const { promise: gate, resolve: release } = Promise.withResolvers<void>();
    const calls = await mockSyncApis(page, { heldImport: { kind: 'dividend', gate } });
    await page.goto('/csv');
    const row = csvRow(page, 'dividend');
    await row.getByTestId('csv-file-input').setInputFiles(
      path.resolve('../backend/tests/fixtures/rakuten/dividendlist.csv'),
    );
    await expect.poll(() => calls.import).toEqual(['dividend']);
    const fetch = page.getByTestId('csv-fetch-button');
    await fetch.click();
    await expect(fetch).toBeDisabled();
    const nav = page.getByRole('navigation');
    await nav.getByRole('link', { name: '取引明細' }).click();
    await expect(row).toHaveCount(0);
    await nav.getByRole('link', { name: 'CSV管理' }).click();
    await expect(fetch).toBeDisabled();
    release();
    await expect(fetch).toBeEnabled();
    await expect(savedCount(page, 'dividend')).toContainText('1');
    await expect(page.getByTestId('csv-sync-cancelled')).toHaveCount(0);
    await expect(row).toContainText('最終取り込み');
  });

  test('保存中に資産管理へ戻ると、応答後は変更された国内株式だけ取り直す', async ({ page }) => {
    await mockSession(page);
    const { promise: gate, resolve: release } = Promise.withResolvers<void>();
    const calls = await mockSyncApis(page, { heldImport: { kind: 'assetbalance', gate } });
    await page.goto('/csv');
    await csvRow(page, 'assetbalance').getByTestId('csv-file-input').setInputFiles({
      name: 'balance.csv', mimeType: 'text/csv', buffer: Buffer.from(SYNC_KINDS[0].csv),
    });
    await expect.poll(() => calls.import).toEqual(['assetbalance']);
    expect(calls.list).toEqual([]);
    // 資産管理の予想分配金は取引明細と同じ API を商品指定で使う。
    await page.route(/\/dividends\?.*product=/, route => route.fulfill(json(paginated([]))));
    await page.getByRole('navigation').getByRole('link', { name: '資産管理' }).click();
    await expect.poll(() => calls.list.slice().sort()).toEqual(['assetbalance', 'fundbalance']);
    release();
    await expect(page.getByText('架空同期銘柄').first()).toBeVisible();
    expect(calls.list.slice().sort()).toEqual(['assetbalance', 'assetbalance', 'fundbalance']);
  });

  test('取り込み中は同じ種類の削除だけを止め、開いていた確認画面でも確定できない', async ({ page }) => {
    await mockSession(page);
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const calls = await mockSyncApis(page, { assetSavedTotal: 1, heldImport: { kind: 'assetbalance', gate } });
    await mockCsvKindStats(page, { counts: () => ({ assetbalance: 1, dividend: 3 }) });
    await page.goto('/csv');
    await openCsvDelete(page, 'assetbalance');
    const dialog = page.getByRole('dialog');
    const confirm = dialog.getByRole('button', { name: /削除/ });
    await expect(confirm).toBeEnabled();
    await csvRow(page, 'assetbalance').getByTestId('csv-file-input').setInputFiles({
      name: 'balance.csv', mimeType: 'text/csv', buffer: Buffer.from(SYNC_KINDS[0].csv),
    });
    await expect.poll(() => calls.import.length).toBe(1);
    await expect(confirm).toBeDisabled();
    await dialog.getByRole('button', { name: 'キャンセル' }).click();
    const remove = page.getByRole('button', { name: '削除', exact: true });
    await openCsvMenu(page, 'assetbalance');
    await expect(remove).toBeDisabled();
    await page.keyboard.press('Escape');
    await openCsvMenu(page, 'dividend');
    await expect(remove).toBeEnabled();
    await page.keyboard.press('Escape');
    release();
    await openCsvMenu(page, 'assetbalance');
    await expect(remove).toBeEnabled();
  });

  test('削除中は取り込みを止め、応答が失われても再送せず統計だけ取り直す', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page, { assetSavedTotal: 1 });
    let deletes = 0;
    let refreshed = false;
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    await mockCsvKindStats(page, { counts: () => ({ assetbalance: deletes ? 0 : 1 }) });
    await page.route(SYNC_KINDS[0].listPath, async (route) => {
      if (route.request().method() === 'DELETE') {
        deletes += 1;
        await gate;
        return deletes === 1 ? route.abort() : route.fulfill(json({}));
      }
      if (!deletes) return route.fallback();
      refreshed = true;
      return route.fulfill(json(paginated([])));
    });
    await page.goto('/csv');
    await openCsvDelete(page, 'assetbalance');
    await page.getByRole('dialog').getByRole('button', { name: /削除/ }).click();
    await expect.poll(() => deletes).toBe(1);
    const fetch = page.getByTestId('csv-fetch-button');
    const file = csvRow(page, 'assetbalance').getByTestId('csv-file-input');
    await expect(fetch).toBeDisabled();
    await expect(file).toBeDisabled();
    await expect(csvRow(page, 'dividend').getByTestId('csv-file-input')).toBeEnabled();
    release();
    await expect(savedCount(page, 'assetbalance')).toContainText('0');
    expect(deletes).toBe(1);
    expect(refreshed).toBe(false);
    await expect(page.getByRole('dialog').getByRole('alert')).toBeVisible();
    await expect(page.getByRole('dialog').getByRole('button', { name: /削除/ })).toBeDisabled();
    await expect(fetch).toBeEnabled();
    await expect(file).toBeEnabled();
  });

  for (const kind of ['assetbalance', 'dividend'] as const) {
    test(kind + ' の保存結果が不明なら再送せず統計だけ取り直す', async ({ page }) => {
      await mockSession(page);
      const calls = await mockSyncApis(page);
      const fixture = SYNC_KINDS.find((item) => item.kind === kind)!;
      let writes = 0;
      await mockCsvKindStats(page, { counts: () => ({ [kind]: writes ? 2 : 1 }) });
      await page.route(fixture.importPath, (route) => {
        writes += 1;
        calls.list.length = 0;
        return route.fulfill({ status: writes === 1 ? 503 : 400, body: '{}' });
      });
      await page.goto('/csv');
      await expect(savedCount(page, kind)).toContainText('1');
      await csvRow(page, kind).getByTestId('csv-file-input').setInputFiles({
        name: kind + '.csv', mimeType: 'text/csv', buffer: Buffer.from(fixture.csv),
      });
      await expect(csvRow(page, kind).getByTestId('status-detail')).toBeVisible();
      expect(writes).toBe(1);
      await expect(savedCount(page, kind)).toContainText('2');
      expect(calls.list).toEqual([]);
    });
  }

  test('取り込み応答待ちにログアウトすると残りの取り込み POST は送らない', async ({ page }) => {
    // ログアウト(DELETE)で以後は未認証に切り替わるセッション
    let loggedIn = true;
    await page.route(/\/api\/v1\/session$/, (route) => {
      if (route.request().method() === 'DELETE') {
        loggedIn = false;
        return route.fulfill(json({ message: 'ok' }));
      }
      return route.fulfill(
        loggedIn
          ? json(USER)
          : { status: 401, contentType: 'application/json', body: '{"message":"unauthorized"}' },
      );
    });
    let releasePreview: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      releasePreview = resolve;
    });
    const calls = await mockSyncApis(page, { heldPreview: { kind: 'assetbalance', gate } });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitAllCsvs(page);

    // 先頭の種類が preview 応答待ちの間にログアウトする
    await expect.poll(() => calls.preview.includes('assetbalance')).toBe(true);
    await page.getByRole('button', { name: /テストユーザーのアカウントメニュー/ }).click();
    await page.getByRole('menuitem', { name: 'ログアウト' }).click();
    await expect(csvRow(page, 'assetbalance')).toHaveCount(0);

    releasePreview();
    // preview の応答が戻っても旧セッションの取り込みは送らない
    await page.waitForTimeout(500);
    expect(calls.import).toEqual([]);
  });

  test('500行目と501行目の数量表記が違っても同じ取引は一度に送る', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockExtension(page);
    const sent: string[][] = [];
    const records = (body: string) => body.split(/\r?\n/).filter((line) => line.startsWith('2026/'));
    await page.route(/\/domestic-stock-import-validations$/, (route) => {
      const rows = records(route.request().postData() ?? '').map((line) => ({
        shares: Number(line.split(',')[7]),
      }));
      return route.fulfill(json({ total_rows: rows.length, valid_rows: rows.length, errors: [], rows }));
    });
    await page.route(/\/domestic-stock-imports$/, (route) => {
      const rows = records(route.request().postData() ?? '');
      sent.push(rows);
      return route.fulfill(json({ inserted: rows.length, skipped: 0, errors: [] }));
    });
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    const trade = (shares: string) => `2026/03/02,2026/03/04,9904,架空株,特定,-,売付,${shares},1500,150000,1490,1000`;
    const content = [
      '約定日,受渡日,銘柄コード,銘柄名,口座,信用区分,取引,数量[株],売却/決済単価[円],売却/決済額[円],平均取得価額[円],実現損益[円]',
      ...Array.from({ length: 499 }, (_, i) => trade(String(i + 101))),
      trade('100'),
      trade('100.0'),
    ].join('\n');
    await emitMessage(page, {
      type: 'result',
      csvs: [{ kind: 'domesticstock', content, fetchedAt: new Date().toISOString() }],
      failures: [],
    });
    await expect.poll(() => sent.flat().length).toBe(501);
    expect(sent.every((chunk) => chunk.length <= 500)).toBe(true);
    expect(sent.some((chunk) => chunk.includes(trade('100')) && chunk.includes(trade('100.0')))).toBe(true);
  });

  async function holdFirstDividendImport(page: Page) {
    let releaseImport: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      releaseImport = resolve;
    });
    const calls = await mockSyncApis(page, { heldImport: { kind: 'dividend', gate } });
    await page.route(/\/dividend-import-validations$/, (route) => {
      const rows = (route.request().postData() ?? '').split(/\r?\n/)
        .filter((line) => line.startsWith('2026/'))
        .map((line) => ({ security_name: line.split(',')[3] }));
      return route.fulfill(json({ total_rows: rows.length, valid_rows: rows.length, errors: [], rows }));
    });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    // 追加系の取り込みは500行ごとの分割送信(2チャンク目が残る形にする)
    const dividendCsv =
      '入金日,商品,口座,銘柄\n' +
      Array.from({ length: 501 }, (_, i) => `2026/10/01,国内株式,特定,${SECRET_MARK}${i}`).join(
        '\n',
      ) +
      '\n';
    await emitMessage(page, {
      type: 'result',
      csvs: [
        { kind: 'dividend', content: dividendCsv, fetchedAt: '2026-10-23T00:00:00Z' },
      ],
      failures: [],
    });

    await expect.poll(() => calls.import.includes('dividend')).toBe(true);
    return { calls, releaseImport };
  }

  test('分割送信の途中で別タブの利用者が変わると残りを送らず、取り込みを再開できる', async ({ page, context }) => {
    let user = USER;
    await context.route(/\/api\/v1\/session$/, route => route.fulfill(json(user)));
    const { calls, releaseImport } = await holdFirstDividendImport(page);
    user = { ...USER, id: '00000000-0000-0000-0000-000000000003', name: '別の利用者' };
    const other = await context.newPage();
    await other.goto('/settings');
    await expect(page.getByRole('button', { name: /別の利用者/ })).toBeVisible();
    const response = page.waitForResponse(/\/dividend-imports$/);
    releaseImport();
    await (await response).finished();
    await page.getByTestId('csv-fetch-button').click();
    await emitMessage(page, {
      type: 'result',
      csvs: [{ kind: 'assetbalance', content: SYNC_KINDS[0].csv, fetchedAt: '2026-10-23T00:00:00Z' }],
      failures: [],
    });
    await expect.poll(() => calls.import).toEqual(['dividend', 'assetbalance']);
  });

  test('分割送信の途中でログアウトすると残りのチャンクは送らない', async ({ page }) => {
    let loggedIn = true;
    await page.route(/\/api\/v1\/session$/, (route) => {
      if (route.request().method() === 'DELETE') {
        loggedIn = false;
        return route.fulfill(json({ message: 'ok' }));
      }
      return route.fulfill(
        loggedIn
          ? json(USER)
          : { status: 401, contentType: 'application/json', body: '{"message":"unauthorized"}' },
      );
    });
    const { calls, releaseImport } = await holdFirstDividendImport(page);
    await page.getByRole('button', { name: /テストユーザーのアカウントメニュー/ }).click();
    await page.getByRole('menuitem', { name: 'ログアウト' }).click();
    await expect(csvRow(page, 'dividend')).toHaveCount(0);

    releaseImport();
    // 1チャンク目の応答が戻っても2チャンク目以降は送らない
    await page.waitForTimeout(500);
    expect(calls.import).toEqual(['dividend']);
  });

  test('安全装置で取り込めない CSV は理由を出して取り込まない', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitMessage(page, {
      type: 'result',
      csvs: [
        {
          kind: 'assetbalance',
          content: '<html><body>ログイン</body></html>',
          fetchedAt: '2026-10-23T00:00:00Z',
        },
        { kind: 'dividend', content: '入金日,商品,口座,銘柄\n', fetchedAt: '2026-10-23T00:00:00Z' },
      ],
      failures: [],
    });
    await expect(csvRow(page, 'assetbalance')).toContainText('取り込まなかった');
    await expect(csvRow(page, 'dividend')).toContainText('取り込まなかった');
    // 安全装置で止めた分は preview/import を呼ばない
    expect(calls.import).toEqual([]);
    expect(calls.preview).toEqual([]);
  });

  test('一括取得で中止した種類は行番号と理由だけを表示し、他の種類は保存する', async ({ page }) => {
    let leaked = false;
    page.on('console', message => {
      if (message.text().includes(SECRET_MARK)) leaked = true;
    });
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await mockExtension(page);
    await page.route(/\/api\/v1\/asset-balance-import-validations$/, route =>
      route.fulfill(json({
        total_rows: 2, valid_rows: 1,
        errors: [{ row: 2, message: '保有数量が不正です' }],
        rows: [{ security_name: SECRET_MARK }],
      })),
    );
    await page.goto('/csv');
    const button = page.getByTestId('csv-fetch-button');
    await button.click();
    await emitAllCsvs(page);
    await expect(button).not.toContainText('キャンセル');
    expect(calls.import).toEqual(SYNC_KINDS.slice(1).map(({ kind }) => kind));
    const row = csvRow(page, 'assetbalance');
    await expect(row.getByTestId('status-detail')).toBeVisible();
    await row.getByTestId('status-detail').click();
    await expect(row.getByTestId('status-detail-content')).toContainText(/2行目.*保有数量が不正です/);
    await expect(page.locator('body')).not.toContainText(SECRET_MARK);
    expect(leaked).toBe(false);
  });

  test('取得に失敗した種類は表の行にも「取得できず」と詳細を出す', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockCsvKindStats(page, { counts: () => ({}) });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitFailureResult(page);

    await expect(csvRow(page, 'dividend')).toContainText('取得できず');
    await expect(csvRow(page, 'dividend')).toContainText(/楽天証券.*再読み込み/);
    const detailButton = csvRow(page, 'dividend').getByTestId('status-detail');
    const detail = csvRow(page, 'dividend').getByTestId('status-detail-content');
    await expect(detailButton).toBeVisible();
    await expect(detail).toHaveCount(0);

    await detailButton.click();
    await expect(detail).toBeVisible();

    await detailButton.click();
    await expect(detail).toHaveCount(0);
  });

  test('失敗の詳細は横スクロールせず全文を折り返し、列位置を動かさない', async ({ page }) => {
    const longReason =
      '必要な列が見つかりません。対応形式: 投資信託の保有残高CSV(見出し行の先頭は「投資信託種別」)' +
      '不足している列名を見本と見比べて確認してください。'.repeat(5);
    expect(longReason.length).toBeGreaterThan(150);
    await mockSession(page);
    await mockSyncApis(page);
    await mockCsvKindStats(page, { counts: () => ({}) });
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitMessage(page, {
      type: 'result',
      csvs: [],
      failures: [{ kind: 'dividend', reason: longReason, code: 'unexpected-format' }],
    });
    await expect(csvRow(page, 'dividend')).toContainText('取得できず');

    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 844 });
      const detailButton = csvRow(page, 'dividend').getByTestId('status-detail');
      const detail = csvRow(page, 'dividend').getByTestId('status-detail-content');
      const saved = csvRow(page, 'dividend').getByTestId('saved-count');
      await expect(detailButton).toBeVisible();

      const before = await saved.boundingBox();
      expect(before).not.toBeNull();
      await detailButton.click();
      await expect(detail).toBeVisible();
      await expect(detail).toContainText(longReason);
      const sizes = await detail.evaluate((el) => ({
        scrollWidth: el.scrollWidth,
        clientWidth: el.clientWidth,
      }));
      expect(sizes.scrollWidth).toBeLessThanOrEqual(sizes.clientWidth + 1);
      const pageOverflow = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
      }));
      expect(pageOverflow.scrollWidth).toBeLessThanOrEqual(pageOverflow.innerWidth + 1);
      const opened = await saved.boundingBox();
      expect(opened).not.toBeNull();
      expect(Math.abs((opened?.x ?? 0) - (before?.x ?? 0))).toBeLessThanOrEqual(1);

      await detailButton.click();
      await expect(detail).toHaveCount(0);
      const closed = await saved.boundingBox();
      expect(closed).not.toBeNull();
      expect(Math.abs((closed?.x ?? 0) - (before?.x ?? 0))).toBeLessThanOrEqual(1);
    }
  });

  test('行の操作メニューの再取得はその種類だけを拡張機能へ渡す', async ({ page }) => {
    await mockSession(page);
    const calls = await mockSyncApis(page);
    await mockCsvKindStats(page, { counts: () => ({}) });
    await mockExtension(page);
    await page.goto('/csv');

    await csvRow(page, 'dividend').getByRole('button', { name: 'メニュー' }).click();
    await page.getByRole('button', { name: '楽天証券から再取得' }).click();

    const request = await page.evaluate(
      () => (window as unknown as { __csvSyncMock: { requests: unknown[] } }).__csvSyncMock.requests[0],
    );
    expect(request).toMatchObject({ type: 'fetchLatestCsv', kinds: ['dividend'] });
    // 1種類だけの依頼なので、他の種類の取り込みは始まらない
    expect(calls.preview).toEqual([]);
  });

  test('拡張機能が無いとき導入案内とストアへのリンクが出る', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    // connect 自体が無い環境(Chrome 以外・拡張機能未導入)
    await page.addInitScript(() => {
      (window as unknown as { chrome: unknown }).chrome = {};
    });
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await expect(page.getByText('CSV 取得用の拡張機能が見つかりません')).toBeVisible();
    await expect(
      page.getByRole('link', { name: /Chrome ウェブストアで拡張機能を導入する/ }),
    ).toBeVisible();
  });

  test('file-access-disabled の失敗は設定手順の案内が出る', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockExtension(page);
    await page.goto('/csv');
    await page.getByTestId('csv-fetch-button').click();
    await emitFailureResult(page);
    await expect(csvRow(page, 'dividend')).toContainText('取得できず');
    await expect(
      page.getByText('ファイルの URL へのアクセスが許可されていません'),
    ).toBeVisible();
    await expect(page.getByText('「ファイルの URL へのアクセスを許可する」を ON にする')).toBeVisible();
  });

  test('資産管理・取引明細の見出し横にはボタンがなくなり、CSV管理画面で操作する', async ({ page }) => {
    await mockSession(page);
    await mockSyncApis(page);
    await mockExtension(page);

    // 一覧画面にはボタンが出ない
    await page.goto('/receipts');
    await expect(page.getByTestId('receipts-workspace')).toBeVisible();
    await expect(page.getByTestId('csv-fetch-button')).toHaveCount(0);

    await page.goto('/assetbalance');
    await expect(page.getByTestId('csv-fetch-button')).toHaveCount(0);

    // CSV管理画面には取得カードがあり、種類ごとの進行は表へ出る
    await page.goto('/csv');
    await expect(page.getByTestId('csv-fetch-button')).toBeVisible();
    await page.getByTestId('csv-fetch-button').click();
    await emitMessage(page, { type: 'progress', state: 'fetching', kind: 'dividend' });
    await expect(csvRow(page, 'dividend')).toContainText('取得中');
  });

  test('ログインしていないときはボタンが出ない', async ({ page }) => {
    await mockSession(page, false);
    await page.goto('/csv');
    await expect(page.getByTestId('csv-fetch-button')).toHaveCount(0);
  });
});
