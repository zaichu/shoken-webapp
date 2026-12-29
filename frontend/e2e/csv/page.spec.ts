import type { Page } from '@playwright/test';
import { crossMidnight, rolloverTests } from '../support/rollover';
import { expect, test, json, paginated } from '../support/test';
import { csvChoice, csvRow, mockCsvKindStats, rowStatus, savedCount } from '../support/csv-page';

/**
 * CSV 管理ページの表そのものの E2E。
 * 件数・状態は csv-kinds/stats をモックし、一覧 API は空で返す。
 */

const USER = {
  id: '00000000-0000-0000-0000-000000000002',
  email: 'test@example.com',
  name: 'テストユーザー',
};

const LIST_PATHS = [
  /\/api\/v1\/asset-balances(?:\?.*)?$/,
  /\/api\/v1\/fund-balances(?:\?.*)?$/,
  /\/api\/v1\/dividends(?:\?.*)?$/,
  /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/,
  /\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/,
];

async function mockLists(page: Page) {
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json(USER)));
  for (const path of LIST_PATHS) {
    await page.route(path, (route) => route.fulfill(json(paginated([]))));
  }
}

/** JST の daysAgo 日前 12:00 を、API が返す UTC の ISO 文字列に直す */
function jstNoonIso(daysAgo: number, hour = 12, minute = 0): string {
  const now = new Date(Date.now() + 9 * 60 * 60 * 1000);
  const utcMillis = Date.UTC(
    now.getUTCFullYear(),
    now.getUTCMonth(),
    now.getUTCDate() - daysAgo,
    hour - 9,
    minute,
  );
  return new Date(utcMillis).toISOString();
}

/** JST の daysAgo 日前の日付を YYYY/MM/DD(ゼロ埋め)で書く */
function jstDateLabel(daysAgo: number): string {
  const now = new Date(Date.now() + 9 * 60 * 60 * 1000);
  const date = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() - daysAgo));
  const month = String(date.getUTCMonth() + 1).padStart(2, '0');
  const day = String(date.getUTCDate()).padStart(2, '0');
  return `${date.getUTCFullYear()}/${month}/${day}`;
}

test('5種類の行が出て、状態が最終取込時刻で変わる', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, {
    counts: () => ({ assetbalance: 12, fundbalance: 5 }),
    latest: () => ({
      assetbalance: jstNoonIso(0),
      fundbalance: jstNoonIso(3, 9, 15),
    }),
  });

  await page.goto('/csv');

  for (const kind of [
    'assetbalance',
    'fundbalance',
    'dividend',
    'domesticstock',
    'mutualfund',
  ] as const) {
    await expect(csvRow(page, kind)).toHaveCount(1);
  }

  await expect(savedCount(page, 'assetbalance')).toContainText('12件');
  await expect(csvRow(page, 'assetbalance')).toContainText(`最終取り込み ${jstDateLabel(0)} 12:00`);
  // 古い行も「最終取り込み」だけを出し、「要更新」の文字は出さない。
  // 読み上げ用に「更新が必要」が画面外の文字で付く
  await expect(csvRow(page, 'fundbalance')).toContainText(
    `最終取り込み ${jstDateLabel(3)} 09:15・3日前`,
  );
  await expect(csvRow(page, 'fundbalance')).not.toContainText('要更新');
  await expect(rowStatus(page, 'fundbalance')).toHaveAttribute('data-status', 'stale');
  await expect(rowStatus(page, 'fundbalance')).toContainText('更新が必要');
  await expect(csvRow(page, 'dividend')).toContainText('保存データがありません');
  await expect(csvRow(page, 'domesticstock')).toContainText('保存データがありません');
  await expect(csvRow(page, 'mutualfund')).toContainText('保存データがありません');
});

test('件数の初回取得に失敗しても再読み込みで件数が戻る', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, { counts: () => ({ dividend: 64 }) });
  await page.route(/\/csv-kinds\/stats$/, route => route.fulfill(json({}, 400)), { times: 1 });
  await page.goto('/csv');
  const failure = page.getByTestId('list-load-error');
  await expect(failure.getByRole('alert')).toBeVisible();
  await failure.getByRole('button').click();
  await expect(savedCount(page, 'dividend')).toContainText('64');
  await expect(failure).toHaveCount(0);
});

test('5種類から選べて、0件の種類は削除だけ選べない', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: 12, fundbalance: 5 }) });
  await page.goto('/csv');

  const file = page.getByRole('button', { name: 'CSVファイルから取り込み' });
  await file.click();
  await expect(page.getByRole('group').getByRole('button')).toHaveCount(5);
  await expect(csvChoice(page, 'dividend')).toBeEnabled();
  await page.getByRole('button', { name: '種類を選んで削除' }).click();
  await expect(file).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByRole('group').getByRole('button')).toHaveCount(5);
  await expect(csvChoice(page, 'dividend')).toBeDisabled();
  const first = csvChoice(page, 'assetbalance');
  const second = csvChoice(page, 'fundbalance');
  await expect(first).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(second).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(second).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(first).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toContainText('資産管理(国内株式)');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: '種類を選んで削除' })).toBeFocused();
});

test('残高は当日だけ新しく、明細は7日以内が新しい', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, {
    counts: () => ({
      assetbalance: 1,
      fundbalance: 1,
      dividend: 1,
      domesticstock: 1,
    }),
    latest: () => ({
      assetbalance: jstNoonIso(0),
      fundbalance: jstNoonIso(3),
      dividend: jstNoonIso(3),
      domesticstock: jstNoonIso(8),
    }),
  });

  await page.goto('/csv');

  const statusOf = (kind: 'assetbalance' | 'fundbalance' | 'dividend' | 'domesticstock' | 'mutualfund') =>
    csvRow(page, kind).locator('span[data-status]');
  await expect(statusOf('assetbalance')).toHaveAttribute('data-status', 'fresh');
  await expect(statusOf('fundbalance')).toHaveAttribute('data-status', 'stale');
  await expect(statusOf('dividend')).toHaveAttribute('data-status', 'fresh');
  await expect(statusOf('domesticstock')).toHaveAttribute('data-status', 'stale');
  await expect(statusOf('mutualfund')).toHaveAttribute('data-status', 'never');
});

for (const name of ['CSVファイルから取り込み', '種類を選んで削除']) {
  test(`${name}の一覧は外側とEscで閉じてフォーカスを戻す`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 600 });
    await mockLists(page);
    await mockCsvKindStats(page, { counts: () => ({ assetbalance: 12, domesticstock: 36 }) });
    await page.goto('/csv');
    const trigger = page.getByRole('button', { name });
    const first = csvChoice(page, 'assetbalance');
    const last = csvChoice(page, 'mutualfund');
    await trigger.click();
    await expect(first).toBeFocused();
    const button = (await trigger.boundingBox())!;
    const top = (await first.boundingBox())!.y;
    const bottom = (await last.boundingBox())!;
    if (name === 'CSVファイルから取り込み') {
      expect(top).toBeGreaterThanOrEqual(button.y + button.height);
    } else {
      expect(bottom.y + bottom.height).toBeLessThanOrEqual(button.y);
    }
    await expect(first).toBeInViewport({ ratio: 1 });
    await expect(last).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Escape');
    await expect(first).toBeHidden();
    await expect(trigger).toBeFocused();
    await page.keyboard.press('Space');
    await expect(first).toBeFocused();
    await page.getByRole('heading', { name: '楽天証券から最新のデータを取得' }).click();
    await expect(first).toBeHidden();
    await expect(trigger).toBeFocused();
  });
}

test('取り込み一覧をTabで抜けると閉じて再取得にフォーカスが残る', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, { counts: () => ({ assetbalance: 12 }) });
  await page.goto('/csv');
  const trigger = page.getByRole('button', { name: 'CSVファイルから取り込み' });
  await trigger.press('Enter');
  await expect(csvChoice(page, 'assetbalance')).toBeFocused();
  for (let i = 0; i < 5; i++) await page.keyboard.press('Tab');
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(csvRow(page, 'assetbalance').getByRole('button', { name: '再取得' })).toBeFocused();
});

test('キーボードで選んだ種類のファイル選択を開き、一覧を閉じる', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, { counts: () => ({}) });
  await page.goto('/csv');
  const trigger = page.getByRole('button', { name: 'CSVファイルから取り込み' });
  await page.getByTestId('csv-fetch-button').press('Tab');
  await expect(trigger).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(csvChoice(page, 'assetbalance')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Enter');
  const file = await chooser;
  expect(await file.element().evaluate(input => input.closest('tr')?.dataset.kind)).toBe('fundbalance');
  await file.setFiles([]);
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(trigger).toBeFocused();
});

test('`?kind=` を付けても何も開かない', async ({ page }) => {
  await mockLists(page);
  await mockCsvKindStats(page, {
    counts: () => ({ assetbalance: 12 }),
  });

  // `?kind=` を付けても何も開かない。行ごとの隠し入力は付いている
  await page.goto('/csv?kind=dividend');
  await expect(csvRow(page, 'dividend')).toBeVisible();
  await expect(csvRow(page, 'dividend').getByTestId('csv-file-input')).toBeAttached();
});

for (const width of [1280, 390]) {
  test(`読み込み前後・取得中でボタンと保存済み列が動かない (${width}px)`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 1280 ? 800 : 844 });
    await mockLists(page);
    await mockCsvKindStats(page, {
      counts: () => ({ assetbalance: 12345, fundbalance: 30 }),
      latest: () => ({ assetbalance: jstNoonIso(0, 21, 39) }),
    });
    let releaseStats!: () => void;
    const statsReady = new Promise<void>(resolve => { releaseStats = resolve; });
    let statsRequested!: () => void;
    const statsRequest = new Promise<void>(resolve => { statsRequested = resolve; });
    await page.route(/\/api\/v1\/csv-kinds\/stats$/, async route => {
      statsRequested();
      await statsReady;
      await route.fallback();
    });
    await page.addInitScript(() => {
      (window as unknown as { chrome: unknown }).chrome = {
        runtime: {
          connect: () => ({
            onMessage: { addListener: () => {} },
            onDisconnect: { addListener: () => {} },
            postMessage: () => {},
            disconnect: () => {},
          }),
        },
      };
    });

    try {
      await page.goto('/csv');
      await statsRequest;
      const button = page.getByTestId('csv-fetch-button');
      await expect(button).toBeEnabled();
      await expect(button).toContainText('すべて取得');
      await expect(page.getByText('最終取得')).toHaveCount(0);
      const countHeader = page.locator('thead th').nth(1);
      const countCells = page.locator('tr[data-kind] > td:nth-child(2)');
      await expect(countCells).toHaveCount(5);
      // スマホは見出しが非表示なので、実際に見える件数セルの位置も比べる。
      const positions = async () => ({
        button: await button.evaluate(el => ({ x: el.getBoundingClientRect().x, y: el.getBoundingClientRect().y })),
        header: await countHeader.evaluate(el => el.getBoundingClientRect().x),
        counts: await countCells.evaluateAll(cells => cells.map(cell => cell.getBoundingClientRect().x)),
      });
      const before = await positions();

      releaseStats();
      await expect(savedCount(page, 'assetbalance')).toContainText('12345');
      await expect(page.getByText('最終取得')).toHaveCount(0);
      expect(await positions()).toEqual(before);

      for (const name of ['CSVファイルから取り込み', '種類を選んで削除']) {
        const trigger = page.getByRole('button', { name });
        await trigger.click();
        await expect(trigger).toHaveAttribute('aria-expanded', 'true');
        expect(await positions()).toEqual(before);
        await page.keyboard.press('Escape');
        expect(await positions()).toEqual(before);
      }

      await button.click();
      await expect(button).toBeEnabled();
      await expect(button).toContainText('キャンセル');
      await expect(csvRow(page, 'assetbalance').getByRole('button', { name: '再取得' })).toBeDisabled();
      expect(await positions()).toEqual(before);
    } finally {
      releaseStats();
    }
  });
}

for (const [width, standard] of [[360, 16], [768, 16], [390, 32]]) {
  test(`種類・件数・最終取り込みが再取得に重ならない (${width}px、標準フォント${standard}px)`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    const session = await page.context().newCDPSession(page);
    await session.send('Page.setFontSizes', { fontSizes: { standard } });
    await mockLists(page);
    await mockCsvKindStats(page, {
      counts: () => ({ assetbalance: 12, fundbalance: 999999 }),
      latest: () => ({ assetbalance: jstNoonIso(359), fundbalance: jstNoonIso(0) }),
    });
    await page.goto('/csv');
    await expect(rowStatus(page, 'assetbalance')).toContainText(jstDateLabel(359));
    await expect(rowStatus(page, 'assetbalance')).toContainText('359');
    await expect(savedCount(page, 'assetbalance')).toContainText('12');
    const rows = page.locator('tr[data-kind]');
    await expect(rows).toHaveCount(5);
    for (const row of await rows.all()) {
      const readable = await row.evaluate((tr) => {
        const bounds = tr.getBoundingClientRect();
        const rects = [tr.querySelector('button')!.getBoundingClientRect()];
        for (const cell of Array.from(tr.querySelectorAll('td')).slice(0, 3)) {
          // セルの枠や読み上げ専用の追記を除き、表示する本文を行ごとに測る。
          const text = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT).nextNode();
          if (!text) return false;
          const range = document.createRange();
          range.selectNodeContents(text);
          const lines = Array.from(range.getClientRects());
          if (!lines.length) return false;
          for (const line of lines) {
            if (line.left < bounds.left || line.right > bounds.right) return false;
            const overlaps = rects.some(r =>
              line.left < r.right && r.left < line.right && line.top < r.bottom && r.top < line.bottom,
            );
            if (overlaps) return false;
          }
          rects.push(...lines);
        }
        return true;
      });
      expect(readable, await row.getAttribute('data-kind') ?? '').toBe(true);
    }
    await page.getByRole('button', { name: '種類を選んで削除' }).click();
    const remove = csvChoice(page, 'assetbalance');
    await expect(remove).toBeEnabled();
    await remove.click({ trial: true });
    const main = page.getByRole('main');
    expect(await main.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  });
}

test.describe('390px', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('行の状態は件数と重ならず、再取得は各行に1つだけ出る', async ({ page }) => {
    await mockLists(page);
    await mockCsvKindStats(page, {
      counts: () => ({ assetbalance: 12345, fundbalance: 30 }),
      latest: () => ({ assetbalance: jstNoonIso(0, 21, 39), fundbalance: jstNoonIso(30, 9, 15) }),
    });

    await page.goto('/csv');
    await expect(csvRow(page, 'assetbalance')).toContainText(`最終取り込み ${jstDateLabel(0)} 21:39`);

    // 種類名は1行のまま(折り返すと行の高さが増える)。状態は長いとき折り返してよい
    const wrapped = await page
      .locator('tbody tr[data-kind] td:nth-child(1)')
      .evaluateAll((cells) =>
        cells.map((cell) => {
          const span = cell.querySelector('span') ?? cell;
          const lineHeight = parseFloat(getComputedStyle(span).lineHeight);
          return span.getBoundingClientRect().height > lineHeight * 1.5;
        }),
      );
    expect(wrapped.every((value) => value === false)).toBe(true);

    // 状態の文字と件数の矩形は重ならない(件数は1行目の右、状態は2行目)
    for (const kind of [
      'assetbalance',
      'fundbalance',
      'dividend',
      'domesticstock',
      'mutualfund',
    ] as const) {
      const statusBox = await rowStatus(page, kind).boundingBox();
      const countBox = await savedCount(page, kind).boundingBox();
      expect(statusBox).not.toBeNull();
      expect(countBox).not.toBeNull();
      const overlaps =
        statusBox!.x < countBox!.x + countBox!.width &&
        countBox!.x < statusBox!.x + statusBox!.width &&
        statusBox!.y < countBox!.y + countBox!.height &&
        countBox!.y < statusBox!.y + statusBox!.height;
      expect(overlaps).toBe(false);
    }

    for (const kind of [
      'assetbalance',
      'fundbalance',
      'dividend',
      'domesticstock',
      'mutualfund',
    ] as const) {
      await expect(csvRow(page, kind).getByRole('button', { name: '再取得' })).toHaveCount(1);
    }
  });
});

rolloverTests(yearEnd => {
  test('全行の経過日数が同時に切り替わり、再表示後と一致する', async ({ page }) => {
    await mockLists(page);
    const date = yearEnd ? '2026-12-31' : '2027-01-31';
    const now = new Date(date + 'T00:00:00+09:00');
    const today = now.toISOString();
    const weekAgo = new Date(+now - 7 * 86400000).toISOString();
    await mockCsvKindStats(page, {
      counts: () => ({ assetbalance: 1, fundbalance: 1, dividend: 1, domesticstock: 1, mutualfund: 1 }),
      latest: () => ({
        assetbalance: today, fundbalance: today, dividend: weekAgo, domesticstock: weekAgo, mutualfund: weekAgo,
      }),
    });
    await page.goto('/csv');
    await expect(page.locator('tr[data-kind] [data-status="fresh"]')).toHaveCount(5);
    await crossMidnight(page);
    const verify = async () => {
      await expect(page.locator('tr[data-kind] [data-status="stale"]')).toHaveCount(5);
      await expect(rowStatus(page, 'assetbalance')).toContainText('1日前');
      await expect(rowStatus(page, 'dividend')).toContainText('8日前');
    };
    await verify();
    await page.reload();
    await verify();
  });
});
