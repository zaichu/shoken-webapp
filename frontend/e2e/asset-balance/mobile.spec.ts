import type { Page } from '@playwright/test';
import { expect, test, json, paginated, mockSession, mockEmptyFundBalances } from '../support/test';
import { expectAmountFits, listTotal } from '../support/layout';
import { csvRow } from '../support/csv-page';

const SYN_AUTO = {
  id: 'asset-balance-1',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9904',
  security_name: '架空自動車',
  shares: 100,
  average_purchase_price: 2500,
  total_purchase_amount: 250000,
  current_price: 2600,
  daily_change: 50,
};

const SYN_ELECTRONICS = {
  id: 'asset-balance-2',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9914',
  security_name: '架空エレクトロニクス',
  shares: 50,
  average_purchase_price: 3000,
  total_purchase_amount: 150000,
  current_price: 3200,
  daily_change: -20,
};

const SYN_TELECOM = {
  id: 'asset-balance-3',
  created_at: '2026-01-01T00:00:00Z',
  security_code: '9910',
  security_name: '架空電信電話',
  shares: 200,
  average_purchase_price: 150,
  total_purchase_amount: 30000,
  current_price: 160,
  daily_change: 1,
};

async function setupAssetBalanceMocks(page: Page) {
  await mockSession(page);
  await mockEmptyFundBalances(page);

  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) => {
    if (route.request().method() !== 'GET') {
      return route.abort();
    }
    const data = [SYN_AUTO, SYN_ELECTRONICS, SYN_TELECOM];
    return route.fulfill(
      json({
        data,
        total: data.length,
        page: 1,
        per_page: 1000,
      }),
    );
  });

  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
}

async function gotoAssetBalance(page: Page) {
  await page.goto('/assetbalance?tab=stock');
  await expect(listTotal(page)).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  await setupAssetBalanceMocks(page);
});

test('文字拡大時も保有件数と構成比・CSV管理のリンクが読めて往復できる', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 844 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await gotoAssetBalance(page);
  const count = page.getByTestId('asset-search-count-mobile');
  await expectAmountFits(count);
  for (const [link, path] of [
    [page.getByTestId('asset-composition-link'), '/assetbalance/composition'],
    [page.getByRole('link', { name: 'CSV管理' }), '/csv'],
  ] as const) {
    await expectAmountFits(link);
    await link.click();
    await expect(page).toHaveURL(path);
    await page.goBack();
    await expect(count).toBeVisible();
  }
});

for (const standard of [16, 32]) {
  test(`投信の集計で評価損益と率の末尾が見える（${standard}px）`, async ({ page }) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard } });
    await page.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([{
        id: 'fund-large-loss',
        created_at: '2026-01-01T00:00:00Z',
        fund_name: '架空全世界株式インデックスファンド',
        account: '特定',
        dividends_course: '再投資型',
        shares: 1_000_000_000,
        average_purchase_price: 30_000,
        total_purchase_amount: 3_000_000_000,
        base_price: 20_000,
        base_price_day_change: 0,
        base_price_month_change: null,
        market_value: 2_000_000_000,
        profit_loss: -1_000_000_000,
        profit_loss_rate: -33.33,
        total_return: -1_000_000_000,
        price_as_of: '2026-01-05',
        price_source: 'api',
        nav_is_latest: true,
        expected_nav_date: null,
      }]))),
    );
    await page.goto('/assetbalance?tab=fund');
    const summary = listTotal(page);
    const holding = page.getByTestId('asset-fund-list');
    for (const width of [320, 360, 390]) {
      await page.setViewportSize({ width, height: 844 });
      await expectAmountFits(summary.getByText('−¥1,000,000,000', { exact: true }));
      await expectAmountFits(holding.getByText('−¥1,000,000,000', { exact: true }));
      await expectAmountFits(holding.getByText('−33.3%', { exact: true }).filter({ visible: true }));
    }
  });
}

for (const width of [320, 360]) {
  test(`${width}px では検索欄の案内が切れずに読める`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await gotoAssetBalance(page);

    const fits = await page.getByTestId('asset-search-input-inline').evaluate(
      (element: HTMLInputElement) => {
        const style = getComputedStyle(element);
        const context = document.createElement('canvas').getContext('2d');
        if (!context) return false;
        context.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
        const available =
          element.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
        return context.measureText(element.placeholder).width <= available;
      },
    );
    expect(fits).toBe(true);
  });
}

test('390px では検索入力とCSV管理へのリンクにそのまま届く', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);

  // CSV 操作は専用ページに移ったため、一覧にはドロワーがない
  await expect(page.getByTestId('asset-utility-toggle')).toHaveCount(0);
  // 検索入力は常時表示し、並べ替えは入口の1行にまとめる。条件はシートで付ける
  const entry = page.getByTestId('asset-search-sheet-entry');
  await expect(entry).toBeVisible();
  await expect(entry).toContainText('並べ替え');
  const inline = page.getByTestId('asset-search-input-inline');
  await expect(inline).toBeVisible();
  await expect(inline).toBeEditable();
  const main = page.getByTestId('assetbalance-main-stage');
  // 入口を開くと条件と並べ替えのシートが出る
  await entry.click();
  const sheet = page.getByTestId('asset-search-sheet');
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole('searchbox')).toHaveCount(0);
  await expect(sheet.getByTestId('asset-dialog-sort-target')).toHaveValue('market_value');
  await expect(sheet.getByTestId('asset-dialog-sort-order')).toHaveValue('desc');
  // 背景を押すと閉じて入口にフォーカスが戻る
  await page.getByTestId('search-dialog-backdrop').click({ position: { x: 10, y: 10 } });
  await expect(sheet).toBeHidden();
  await expect(entry).toBeFocused();

  // main 内は合計 → 保有内訳
  const summary = listTotal(page);
  const firstRow = page.getByTestId('asset-compact-row').first();
  const summaryBox = await summary.boundingBox();
  const rowBox = await firstRow.boundingBox();
  expect(summaryBox).not.toBeNull();
  expect(rowBox).not.toBeNull();
  expect(summaryBox!.y).toBeLessThan(rowBox!.y);

  await expect(summary).toBeVisible();
  await expect(firstRow).toBeVisible();
  // モバイルはコンパクト行、PC 表は出さない
  await expect(page.getByTestId('asset-holdings-table')).toBeHidden();

  await page.getByRole('link', { name: 'CSV管理' }).click();
  await expect(page).toHaveURL('/csv');
  await expect(csvRow(page, 'assetbalance')).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL('/assetbalance?tab=stock');
  await expect(main).toBeVisible();
});

test('並べ替えの対象と順序は、確定すると一覧に反映される', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);
  const names = page.getByTestId('asset-compact-row').locator('.list-row-name');
  const before = await names.allTextContents();

  const entry = page.getByTestId('asset-search-sheet-entry');
  await entry.click();
  const sheet = page.getByTestId('asset-search-sheet');
  await sheet.getByTestId('asset-dialog-sort-target').selectOption('profit_loss');
  await sheet.getByTestId('asset-dialog-sort-order').selectOption('asc');
  expect(await names.allTextContents()).toEqual(before);
  await sheet.getByTestId('search-dialog-search').click();
  await expect(sheet).toBeHidden();

  await expect(names.first()).toContainText('架空電信電話');

  await entry.click();
  await expect(sheet.getByTestId('asset-dialog-sort-target')).toHaveValue('profit_loss');
  await expect(sheet.getByTestId('asset-dialog-sort-order')).toHaveValue('asc');
});

test('保有行を押すと中央ダイアログで詳細が出る', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);
  const row = page.getByTestId('asset-compact-row').first();
  // 行には評価額と含み損益(符号付き)が出る
  await expect(row).toContainText('架空自動車');
  await expect(row).toContainText('¥260,000');
  await expect(row).toContainText('+¥10,000');
  const rowButton = row.getByTestId('asset-row-button');
  await expect(rowButton).toHaveAttribute('aria-haspopup', 'dialog');
  await rowButton.click();
  const dialog = page.getByTestId('asset-holding-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('架空自動車');
  await expect(dialog.locator('dt')).toHaveText([
    '株価',
    '取得単価',
    '取得額利回り',
    '1株配当',
    '数量',
    '取得総額',
    '評価額',
    '年間予想配当(税引前)',
    '株価の日付',
  ]);
  await dialog.getByTestId('detail-dialog-close').click();
  await expect(dialog).toBeHidden();
  await expect(rowButton).toBeFocused();
  await expect(page).toHaveURL('/assetbalance?tab=stock');
});

test('一覧に無い文字列を入れるとフィルタ済み空状態と解除ボタンが出る', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);

  await page.getByTestId('asset-search-input-inline').fill('9999');
  const heading = page.getByRole('heading', { name: '条件に合う保有がありません' });
  await expect(heading).toBeVisible();
  const clearButton = page.getByTestId('filtered-empty-clear');
  await expect(clearButton).toBeVisible();

  // 解除すると絞り込みも消えて一覧が戻る
  await clearButton.click();
  await expect(heading).toHaveCount(0);
  await expect(page.getByTestId('asset-compact-row').first()).toBeVisible();
});

test('条件のクリアは閉じると捨て、確定すると一覧の検索語も消す', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);
  const input = page.getByTestId('asset-search-input-inline');
  const entry = page.getByTestId('asset-search-sheet-entry');
  const sheet = page.getByTestId('asset-search-sheet');
  const rows = page.getByTestId('asset-compact-row');

  await input.fill('9999');
  await expect(rows).toHaveCount(0);
  await entry.click();
  await sheet.getByTestId('asset-dialog-sort-order').selectOption('asc');
  await sheet.getByTestId('search-dialog-clear').click();
  await sheet.getByRole('button', { name: '閉じる' }).click();
  await expect(input).toHaveValue('9999');
  await expect(rows).toHaveCount(0);

  await entry.click();
  await expect(sheet.getByTestId('asset-dialog-sort-order')).toHaveValue('desc');
  await sheet.getByTestId('search-dialog-clear').click();
  await expect(input).toHaveValue('9999');
  await sheet.getByTestId('search-dialog-search').click();
  await expect(input).toHaveValue('');
  await expect(rows.first()).toBeVisible();
});

test('1023px ではモバイル表示、1024px でPC表示に切り替わる', async ({ page }) => {
  await page.setViewportSize({ width: 1023, height: 844 });
  await gotoAssetBalance(page);

  await expect(listTotal(page)).toBeVisible();
  await expect(page.getByTestId('asset-compact-row').first()).toBeVisible();
  await expect(page.getByTestId('asset-holdings-table')).toBeHidden();

  await page.setViewportSize({ width: 1024, height: 844 });

  await expect(listTotal(page)).toBeVisible();
  await expect(page.getByTestId('asset-compact-row').first()).toBeHidden();
  await expect(page.getByTestId('asset-holdings-table')).toBeVisible();
});

test('表の末尾でスマホ幅に戻してもスクロール位置が変わらない', async ({ page }) => {
  const data = Array.from({ length: 40 }, (_, i) => ({
    ...SYN_AUTO,
    id: `stock-${i}`,
    security_code: String(9900 + i),
    security_name: `架空銘柄${i}`,
    account: '特定',
    prev_close: 2550,
  }));
  await page.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, route => route.fulfill(json(paginated(data))));
  await page.setViewportSize({ width: 390, height: 844 });
  await gotoAssetBalance(page);
  const cards = page.getByTestId('asset-compact-row');
  await expect(cards).toHaveCount(data.length);
  const main = page.getByRole('main');
  await main.evaluate(el => el.scrollTop = el.scrollHeight);
  await page.setViewportSize({ width: 1280, height: 844 });
  await expect(page.getByTestId('asset-table-row')).toHaveCount(data.length);
  const top = () => main.evaluate(el => el.scrollTop);
  const before = await top();
  expect(before).toBeGreaterThan(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(cards).toHaveCount(data.length);
  expect(await top()).toBe(before);
});

test('1920px でも一覧は1カラムでページをはみ出さない', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await gotoAssetBalance(page);

  // CSV 操作は専用ページに移ったためユーティリティレールは無い
  await expect(page.getByTestId('assetbalance-utility-rail')).toHaveCount(0);
  const main = page.getByTestId('assetbalance-main-stage');
  await expect(main).toBeVisible();
  await expect(page.getByTestId('asset-search-input-pc')).toBeVisible();
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(1920);
});
