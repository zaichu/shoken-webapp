import type { Page } from '@playwright/test';
import { expectTableFit, listTotal } from '../support/layout';
import { expect, test, json, paginated, MOCK_USER, mockSession } from '../support/test';
import {
  domesticStocksFixture,
  LONG_FUND_NAME,
  mutualFundsFixture,
} from '../fixtures/receipts-print';

const STOCKS: Array<[string, string]> = [
  ['9904', '架空自動車'],
  ['9910', '架空電信電話'],
  ['9914', '架空エレクトロニクス'],
  ['9907', '架空フィナンシャル・グループ'],
  ['9915', '架空グローバル先端素材ソリューションホールディングス'],
  ['9905', '架空医薬品'],
];

const DIVIDENDS = Array.from({ length: 39 }, (_, i) => {
  const [code, name] = STOCKS[i % STOCKS.length];
  const month = String((i % 12) + 1).padStart(2, '0');
  const day = String((i % 27) + 1).padStart(2, '0');
  return {
    id: `dividend-${i}`,
    user_id: MOCK_USER.id,
    settlement_date: `${1995 + i}-${month}-${day}`,
    product: i % 2 === 0 ? '特定口座' : 'NISA口座',
    account: i % 3 === 0 ? 'SBI証券' : '楽天証券',
    security_code: code,
    security_name: name,
    unit_price: String(10 + i * 3),
    shares: String(1000000 + i * 111111),
    dividends_before_tax: String(12345678 + i * 12345),
    taxes: String(2345678 + i * 1234),
    net_amount_received: String(9876543 + i * 5678),
    created_at: '2024-03-01T00:00:00Z',
  };
});

const DOMESTIC_STOCKS = domesticStocksFixture(MOCK_USER.id);
const MUTUAL_FUNDS = mutualFundsFixture(MOCK_USER.id);

const RECEIPT_TABS = [
  { label: '配当・分配金', slug: 'dividend', count: DIVIDENDS.length },
  { label: '国内株式', slug: 'domesticstock', count: DOMESTIC_STOCKS.length },
  { label: '投資信託', slug: 'mutualfund', count: MUTUAL_FUNDS.length },
] as const;

async function mockApi(page: Page) {
  // 後から登録した route が優先されるため catch-all を先に登録する
  await page.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DIVIDENDS))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DOMESTIC_STOCKS))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(MUTUAL_FUNDS))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ data: [] })),
  );
}

async function gotoReceipts(page: Page) {
  await page.goto('/receipts');
  await expect(page.getByRole('table')).toBeVisible();
}

async function expectNoPageOverflow(page: Page, width: number) {
  const scrollWidth = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(scrollWidth, 'ページ自体は横にはみ出さない').toBeLessThanOrEqual(width + 1);
}

test.beforeEach(async ({ page }) => {
  await mockApi(page);
});

test('3タブで合計の項目を同じ順に読み、対応する表の列も同じ順に並ぶ', async ({ page }) => {
  await gotoReceipts(page);
  const terms = listTotal(page).getByRole('term');
  await expect(terms).toHaveCount(3);
  const labels = await terms.allTextContents();
  for (const tab of RECEIPT_TABS) {
    await page.getByRole('tab', { name: tab.label }).click();
    await expect(terms).toHaveText(labels);
    await expect(page.getByRole('columnheader')).toContainText(labels);
  }
});

test('国内株式の検索結果が同じなら表とカードの行を保ち、変われば更新する', async ({ page }) => {
  await page.goto('/receipts?tab=stock');
  const input = page.getByRole('searchbox');
  const cards = page.getByTestId('receipt-card');
  await expect(cards).toHaveCount(DOMESTIC_STOCKS.length);
  await input.fill('991');
  await expect(cards).toHaveCount(1);
  const row = await page.getByRole('row').filter({ hasText: '9915' }).elementHandle();
  const card = await cards.elementHandle();
  await input.fill('9915');
  expect(await row.evaluate(el => el.isConnected)).toBe(true);
  expect(await card.evaluate(el => el.isConnected)).toBe(true);
  await input.fill('9907');
  await expect(page.getByRole('table')).toContainText('9907');
  await expect(cards).toContainText('9907');
});

test('件数を読み込んでも各タブの位置と大きさが変わらない', async ({ page }) => {
  const counts = Promise.withResolvers<void>();
  await page.route(
    /\/api\/v1\/(dividends|domestic-stock-transactions|mutual-fund-transactions)\b/,
    async (route) => {
      await counts.promise;
      await route.fallback();
    },
  );
  await page.goto('/receipts');
  const tabs = page.getByRole('tab');
  await expect(tabs).toHaveCount(RECEIPT_TABS.length);
  await page.evaluate(() => document.fonts.ready);
  const boxes = () =>
    tabs.evaluateAll((elements) => elements.map((el) => el.getBoundingClientRect().toJSON()));
  const before = await boxes();
  counts.resolve();
  for (const [index, tab] of RECEIPT_TABS.entries()) {
    await expect(tabs.nth(index)).toContainText(`${tab.count}件`);
  }
  expect(await boxes()).toEqual(before);
});

for (const width of [1024, 1280, 1440, 1920]) {
  test(`配当金の検索・期間指定・解除で操作位置が変わらない（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const rows = [
      {
        ...DIVIDENDS[0],
        settlement_date: '2024-11-15',
        dividends_before_tax: '1500000000.25',
        taxes: '300000000',
        net_amount_received: '1200000000.25',
      },
      DIVIDENDS[4],
    ];
    await page.route(/\/api\/v1\/dividends\?/, (route) => route.fulfill(json(paginated(rows))));
    await gotoReceipts(page);
    await expectTableFit(page);
    const search = page.getByRole('search', { name: '取引明細の検索' });
    const input = search.getByPlaceholder('銘柄名・コード');
    const summary = listTotal(page);
    const layout = async () => ({
      summary: await summary.boundingBox(),
      search: await search.boundingBox(),
      tableTop: (await page.getByRole('table').boundingBox())?.y,
    });
    const before = await layout();
    await input.fill('9904');
    await expect(page.getByTestId('list-total-details').filter({ visible: true })).toContainText('1株配当');
    expect(await layout()).toEqual(before);
    const fits = await summary.locator('dt:visible, dd:visible').evaluateAll((cells) =>
      cells.every((cell) => {
        const column = cell.parentElement!.getBoundingClientRect();
        return cell.getBoundingClientRect().right <= column.right;
      }),
    );
    expect(fits, '期間と金額が集計の区切りを越えない').toBe(true);
    await input.fill('該当なし');
    await expect(page.getByRole('table')).toBeHidden();
    expect(await search.boundingBox()).toEqual(before.search);
    await input.fill('');
    await search.getByRole('button', { name: /^期間 / }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: '年', exact: true }).click();
    await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2024');
    await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
    await expect(search).toContainText('1件 / 2件');
    expect(await layout()).toEqual(before);
    await search.getByRole('button', { name: '条件をクリア' }).click();
    await expect(search).toContainText('2件 / 2件');
    expect(await layout()).toEqual(before);
  });
}

for (const width of [1024, 1280, 1440]) {
  test(`取引明細は表と検索欄で、どのタブでも幅${width}pxに収まる`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await gotoReceipts(page);

    await expect(page.getByRole('search', { name: '取引明細の検索' })).toBeVisible();
    await expect(listTotal(page)).toBeVisible();
    // 下部ナビとスマホの検索入口は PC では出さない
    await expect(page.getByTestId('receipts-search-sheet-entry')).toBeHidden();
    await expect(page.locator('.app-bottom-nav')).toBeHidden();

    for (const tab of RECEIPT_TABS) {
      await page.getByRole('tab', { name: tab.label }).click();
      await expect(page.getByRole('tab', { name: tab.label })).toHaveAttribute(
        'aria-selected',
        'true',
      );
      await expect(
        page.getByRole('search', { name: '取引明細の検索' }),
      ).toContainText(`${tab.count}件 / ${tab.count}件`);
      const table = page.getByRole('table');
      await expect(table).toBeVisible();
      const fits = await table.evaluate((element) => {
        const wrapper = element.parentElement!;
        return wrapper.scrollWidth <= wrapper.clientWidth + 1;
      });
      expect(fits, `${tab.label} の表が枠に収まる`).toBe(true);
      await expectNoPageOverflow(page, width);
    }
  });
}

test('PC の検索欄で口座を絞ると一覧・件数・集計が同じ対象になる', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await gotoReceipts(page);

  await page.getByRole('button', { name: /^口座 / }).click();
  const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'SBI証券', exact: true }).click();
  await dialog.getByRole('button', { name: '閉じる' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('button', { name: '口座 SBI証券' })).toBeVisible();

  const expected = DIVIDENDS.filter((row) => row.account === 'SBI証券').length;
  await expect(
    page.getByRole('search', { name: '取引明細の検索' }),
  ).toContainText(`${expected}件 / ${DIVIDENDS.length}件`);
  const table = page.getByRole('table');
  await expect(table).toContainText('SBI証券');
  await expect(table).not.toContainText('楽天証券');

  // 条件をクリアで条件を外すと件数と一覧が元に戻る
  await page.getByRole('button', { name: '条件をクリア' }).click();
  await expect(
    page.getByRole('search', { name: '取引明細の検索' }),
  ).toContainText(`${DIVIDENDS.length}件 / ${DIVIDENDS.length}件`);
  await expect(table).toContainText('楽天証券');
});

test('390px では2行の行表示になり表とPCの検索バーは隠れる', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/receipts');

  const cardList = page.getByTestId('receipt-card-list');
  await expect(cardList).toBeVisible();
  await expect(cardList.getByTestId('receipt-card')).toHaveCount(DIVIDENDS.length);
  await expect(page.getByRole('table')).toBeHidden();
  await expect(page.getByRole('search', { name: '取引明細の検索' })).toBeHidden();
  // 検索入力は常時表示し、並べ替えは入口の1行にまとめる。条件はシートで付ける
  await expect(page.getByTestId('receipts-search-sheet-entry')).toBeVisible();
  await expect(page.getByTestId('receipts-search-sheet-entry')).toContainText(
    '並べ替え',
  );
  await expect(
    page.getByRole('search', { name: '検索', exact: true }).getByPlaceholder('銘柄名・コード'),
  ).toHaveCount(1);
  await expect(
    page.getByRole('search', { name: '検索', exact: true }).getByRole('button', { name: /^期間 / }),
  ).toHaveCount(0);
  await page.getByTestId('receipts-search-sheet-entry').click();
  const sheet = page.getByTestId('receipts-search-sheet');
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole('searchbox')).toHaveCount(0);
  await expect(sheet.getByTestId('receipts-dialog-period')).toBeVisible();
  // Esc で閉じて入口にフォーカスが戻る
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
  await expect(page.getByTestId('receipts-search-sheet-entry')).toBeFocused();
  await expect(page.locator('.app-bottom-nav')).toBeVisible();
  await expectNoPageOverflow(page, 390);
});

test('A4の印字可能領域に全タブが収まり、操作バーは印刷に出ない', async ({ page }) => {
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(
      json(
        paginated(
          MUTUAL_FUNDS.map((row, index) =>
            index === 1 ? { ...row, fund_name: LONG_FUND_NAME } : row,
          ),
        ),
      ),
    ),
  );
  await page.setViewportSize({ width: 1047, height: 718 });
  await page.goto('/receipts');

  for (const tab of RECEIPT_TABS) {
    await page.emulateMedia({ media: 'screen' });
    await page.getByRole('tab', { name: tab.label }).click();
    await expect(page.getByRole('tab', { name: tab.label })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(
      page.getByRole('search', { name: '取引明細の検索' }),
    ).toContainText(`${tab.count}件 / ${tab.count}件`);
    await page.emulateMedia({ media: 'print' });

    const table = page.getByRole('table');
    await expect(table).toBeVisible();
    await expect(page.locator('.pc-header')).toBeHidden();
    await expect(page.locator('.page-frame-head')).toBeHidden();
    await expect(page.getByRole('search', { name: '取引明細の検索' })).toBeHidden();

    const metrics = await table.evaluate((element) => {
      const main = document.querySelector('main');
      const mainRect = main?.getBoundingClientRect();
      const mainStyle = main ? getComputedStyle(main) : undefined;
      const tableRect = element.getBoundingClientRect();
      const lastCellRect = element
        .querySelector('tbody tr:last-child td:last-child')
        ?.getBoundingClientRect();
      return {
        tableLeft: tableRect.left,
        tableRight: tableRect.right,
        lastCellRight: lastCellRect?.right ?? 0,
        mainContentLeft:
          (mainRect?.left ?? 0) + Number.parseFloat(mainStyle?.paddingLeft ?? '0'),
        mainContentRight:
          (mainRect?.right ?? 0) - Number.parseFloat(mainStyle?.paddingRight ?? '0'),
      };
    });
    expect(metrics.tableLeft).toBeGreaterThanOrEqual(metrics.mainContentLeft - 1);
    expect(metrics.tableRight).toBeLessThanOrEqual(metrics.mainContentRight + 1);
    expect(metrics.lastCellRight).toBeLessThanOrEqual(metrics.mainContentRight + 1);
  }
  await page.emulateMedia({ media: 'screen' });
});

test('PCの数値列は折り返さず1行で表示され、表は枠に収まる', async ({ page }) => {
  for (const width of [1024, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    await gotoReceipts(page);

    for (const tab of RECEIPT_TABS) {
      await page.getByRole('tab', { name: tab.label }).click();
      await expect(page.getByRole('tab', { name: tab.label })).toHaveAttribute(
        'aria-selected',
        'true',
      );
      await expect(
        page.getByRole('search', { name: '取引明細の検索' }),
      ).toContainText(`${tab.count}件 / ${tab.count}件`);
      const table = page.getByRole('table');
      await expect(table).toBeVisible();

      const fits = await table.evaluate((element) => {
        const wrapper = element.parentElement!;
        return wrapper.scrollWidth <= wrapper.clientWidth + 1;
      });
      expect(fits, `${tab.label} の表が枠に収まる`).toBe(true);

      const hasWrappedNumberCell = await page.evaluate(() => {
        const visible = (element: Element) => {
          const rect = element.getBoundingClientRect();
          return rect.width > 0 && rect.height > 0 && (element.textContent ?? '').trim().length > 0;
        };
        const numericCells = Array.from(document.querySelectorAll('td.col-num')).filter(visible);
        return numericCells.some((cell) => {
          const range = document.createRange();
          // ボタンの外枠と数字の上端は異なるので、文字の行だけを数える。
          const walker = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
          const lineTops = new Set<number>();
          while (walker.nextNode()) {
            if (!walker.currentNode.textContent?.trim()) continue;
            range.selectNodeContents(walker.currentNode);
            for (const rect of range.getClientRects()) {
              if (rect.height > 0) lineTops.add(Math.round(rect.top));
            }
          }
          return lineTops.size > 1;
        });
      });
      expect(hasWrappedNumberCell, `${tab.label} の数値列が折り返していない`).toBe(false);
      await expectNoPageOverflow(page, width);
    }
  }
});

test('長い銘柄名でも表が枠に収まり右端の税引後列まで見える', async ({ page }) => {
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(
      json(
        paginated(
          MUTUAL_FUNDS.map((row, index) =>
            index === 1 ? { ...row, fund_name: LONG_FUND_NAME } : row,
          ),
        ),
      ),
    ),
  );
  await page.setViewportSize({ width: 1280, height: 900 });
  await gotoReceipts(page);

  await page.getByRole('tab', { name: '投資信託' }).click();
  await expect(
    page.getByRole('search', { name: '取引明細の検索' }),
  ).toContainText(`${MUTUAL_FUNDS.length}件 / ${MUTUAL_FUNDS.length}件`);
  const table = page.getByRole('table');
  await expect(table).toBeVisible();
  await expect(table).toContainText(LONG_FUND_NAME);

  // overflow-clip の枠内に右端セルまで収まるかを幾何で確かめる
  // (scrollWidth だけだと clip ではみ出した分を見落としうる)
  const metrics = await table.evaluate((element) => {
    const wrapper = element.parentElement!;
    const surface = element.closest('.receipt-list-surface')!;
    const lastCell = element.querySelector('tbody tr:last-child td:last-child');
    return {
      tableFits: wrapper.scrollWidth <= wrapper.clientWidth + 1,
      lastCellRight: lastCell?.getBoundingClientRect().right ?? 0,
      surfaceRight: surface.getBoundingClientRect().right,
    };
  });
  expect(metrics.tableFits, '表が枠に収まる').toBe(true);
  expect(metrics.lastCellRight, '右端の税引後列が枠内に見える').toBeLessThanOrEqual(
    metrics.surfaceRight + 1,
  );
});
