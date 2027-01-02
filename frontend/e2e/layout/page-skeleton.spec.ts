import type { Locator, Page } from '@playwright/test';
import { expect, test, json, paginated, MOCK_USER, mockSession } from '../support/test';
import { domesticStockTransactions, mutualFundTransactions, securityPerformance } from '../../scripts/ui-shots/data.mjs';
import { listTotal } from '../support/layout';

const STOCKS = [
  {
    id: 'asset-1',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9901',
    security_name: '架空自動車',
    account: '特定',
    shares: 100,
    average_purchase_price: 5997.6,
    total_purchase_amount: 599760,
    current_price: 6187.25,
    daily_change: 12,
    price_as_of: '2026-10-20',
    prev_close: 6175.25,
  },
  {
    id: 'asset-2',
    created_at: '2026-01-01T00:00:00Z',
    security_code: '9902',
    security_name: '架空精密機器',
    account: '一般',
    shares: 200,
    average_purchase_price: 187.36,
    total_purchase_amount: 37472,
    current_price: 162,
    daily_change: -3,
    price_as_of: '2026-10-20',
    prev_close: 165,
  },
];

const FUNDS = [
  {
    id: 'fund-1',
    created_at: '2026-01-01T00:00:00Z',
    fund_name: '架空バランスファンドA号',
    account: '特定',
    dividends_course: '受取型',
    shares: 10000,
    average_purchase_price: 9970.5,
    total_purchase_amount: 9970,
    base_price: 10012.25,
    base_price_day_change: 5,
    base_price_month_change: 120,
    market_value: 10012,
    profit_loss: 42,
    profit_loss_rate: 0.42,
    total_return: 42,
    price_as_of: '2026-10-20',
    price_source: 'api',
    nav_is_latest: true,
    expected_nav_date: null,
  },
  {
    id: 'fund-2',
    created_at: '2026-01-01T00:00:00Z',
    fund_name: '架空インデックスファンドB号',
    account: '一般',
    dividends_course: '再投資型',
    shares: 20000,
    average_purchase_price: 9500,
    total_purchase_amount: 19000,
    base_price: 9800,
    base_price_day_change: -30,
    base_price_month_change: 120,
    market_value: 19600,
    profit_loss: 600,
    profit_loss_rate: 3.16,
    total_return: 600,
    price_as_of: '2026-10-20',
    price_source: 'csv',
    nav_is_latest: true,
    expected_nav_date: null,
  },
];

const DIVIDENDS = Array.from({ length: 30 }, (_, i) => ({
  id: `dividend-${i}`,
  user_id: MOCK_USER.id,
  settlement_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  product: '国内株式',
  account: i % 2 === 0 ? '特定口座' : 'NISA口座',
  security_code: '9901',
  security_name: '架空自動車',
  unit_price: '100',
  shares: '1000',
  dividends_before_tax: '12345',
  taxes: '2345',
  net_amount_received: '10000',
  created_at: '2026-03-01T00:00:00Z',
}));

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
    route.fulfill(
      json({
        data: FUNDS,
        total: FUNDS.length,
        page: 1,
        per_page: 1000,
        summary: {
          total_market_value: 29612,
          total_purchase_amount: 28970,
          total_daily_change: 0,
          latest_nav_count: FUNDS.length,
          pending_nav_count: 0,
          nav_status: {
            fetched_count: 1,
            failed_count: 0,
            fund_count: FUNDS.length,
            auto_update_target_count: FUNDS.length,
            failure_reason: null,
          },
        },
      }),
    ),
  );
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DIVIDENDS))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
}

for (const width of [390, 1280]) {
  test(`口座の複数選択と解除を3画面で同じ操作で行える（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.clock.setFixedTime(new Date('2026-12-10T03:00:00Z'));
    await setupMocks(page);
    await page.route('**/security-performance*', route => route.fulfill(json(securityPerformance('2026'))));
    await page.route('**/domestic-stock-transactions*', route =>
      route.fulfill(json(paginated(domesticStockTransactions().rows))));
    const mobile = width < 960;
    for (const path of ['/assetbalance', '/receipts', '/performance']) {
      await page.goto(path);
      const search = page.getByRole('search');
      const clear = search.getByRole('button', { name: '条件をクリア' });
      if (path === '/performance') await clear.click();
      await expect(clear).toBeDisabled();
      if (mobile) await search.getByRole('button', { name: '条件・並べ替え' }).click();
      const field = (mobile ? page.getByRole('dialog') : search).getByRole('button', { name: /^口座/ });
      await expect(field).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const initial = await field.boundingBox();
      await field.click();
      const menu = page.getByRole('dialog', { name: '口座を選ぶ' });
      const choices = menu.locator('button[aria-pressed="false"]');
      const first = choices.first();
      const second = choices.nth(1);
      const names = [await first.innerText(), await second.innerText()];
      const option = (name: string) => menu.getByRole('button', { name, exact: true });
      for (const name of names) await option(name).click();
      await expect(menu.getByRole('button', { pressed: true })).toHaveCount(2);
      await option('閉じる').click();
      await expect(field).toContainText(names.join('、'));
      expect(await field.boundingBox()).toEqual(initial);
      await field.click();
      for (const name of names) await option(name).click();
      await expect(option('すべて')).toHaveAttribute('aria-pressed', 'true');
      await option(names[0]).click();
      await page.getByTestId('condition-backdrop').click({ position: { x: 4, y: 4 } });
      await expect(menu).toBeHidden();
      if (mobile) await page.getByTestId('search-dialog-search').click();
      await expect(clear).toBeEnabled();
      await page.getByRole('tab', { name: /国内株式/ }).click();
      await expect(search).toContainText(names[0]);
      await clear.click();
      await expect(clear).toBeDisabled();
    }
  });
}

// ページの骨格の各段。上下の順と、段どうしの間隔と左端を測る
type Skeleton = {
  tops: number[];
  bottoms: number[];
  lefts: number[];
};

async function measureSkeleton(page: Page, selectors: string[]): Promise<Skeleton> {
  const boxes = await page.evaluate((sels) => {
    return sels.map((sel) => {
      const element = document.querySelector(sel);
      if (!element) {
        throw new Error(`要素が見つかりません: ${sel}`);
      }
      const rect = element.getBoundingClientRect();
      return { top: rect.top, bottom: rect.bottom, left: rect.left };
    });
  }, selectors);
  return {
    tops: boxes.map((box) => box.top),
    bottoms: boxes.map((box) => box.bottom),
    lefts: boxes.map((box) => box.left),
  };
}

const ASSET_SELECTORS = [
  '.page-skeleton-tabs',
  '.page-skeleton-search',
  '.asset-table',
];

const RECEIPT_SELECTORS = [
  '.page-skeleton-tabs',
  '.page-skeleton-search',
  '.receipts-table',
];

async function searchPosition(page: Page) {
  const search = page.getByRole('search');
  await expect(search).toBeVisible();
  const field = await search.locator('.search-field').boundingBox();
  const conditions = await search.locator('.add-condition-row').boundingBox();
  await expect(page.getByRole('main')).toHaveJSProperty('scrollLeft', 0);
  for (const area of [page.getByRole('main'), search]) {
    expect(await area.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  }
  return { x: field!.x, y: field!.y, left: conditions!.x, top: conditions!.y };
}

async function setupListMocks(page: Page) {
  await page.clock.setFixedTime(new Date('2026-12-10T03:00:00Z'));
  await setupMocks(page);
  await page.route('**/domestic-stock-transactions*', route =>
    route.fulfill(json(paginated(domesticStockTransactions().rows))));
  await page.route('**/mutual-fund-transactions*', route =>
    route.fulfill(json(paginated(mutualFundTransactions().rows))));
}

async function totalStyle(page: Page) {
  return listTotal(page).evaluate(total => ({
    height: total.getBoundingClientRect().height,
    labels: [...new Set(Array.from(total.querySelectorAll('dt'), el => getComputedStyle(el).fontWeight))],
    values: [...new Set(Array.from(total.querySelectorAll('dd'), el => getComputedStyle(el).fontSize))],
  }));
}

for (const width of [1024, 1280]) {
  test(`タブや条件を替えても検索と表の位置が変わらず、横に収まる（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await setupListMocks(page);
    await page.route('**/security-performance*', route => route.fulfill(json(securityPerformance('2026'))));

    let reference: Awaited<ReturnType<typeof totalStyle>> | undefined;
    for (const path of ['/assetbalance', '/receipts', '/performance']) {
      await page.goto(path);
      const surface = page.locator('.asset-list-surface:visible, .receipt-list-surface:visible').first();
      await expect(surface).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const position = await searchPosition(page);
      const top = (await surface.boundingBox())!.y;
      const style = await totalStyle(page);
      reference ??= style;
      expect(style).toEqual(reference);
      expect(position.top).toBeGreaterThan(position.y);
      expect(position.left).toBe(position.x);
      const account = page.getByRole('button', { name: /^口座 / });
      await account.click();
      const dialog = page.getByRole('dialog');
      await dialog.getByRole('button', { name: '特定', exact: true }).click();
      await expect(dialog).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
      await expect(account).toHaveAccessibleName(/口座 特定/);
      expect(await searchPosition(page)).toEqual(position);
      expect((await surface.boundingBox())!.y).toBe(top);
      await page.getByRole('search').getByRole('button', { name: '条件をクリア' }).click();

      if (path === '/performance') {
        await expect(listTotal(page).getByRole('term').last()).toContainText('通算');
        expect(await totalStyle(page)).toEqual(reference);
      }
      if (path === '/receipts') {
        await page.getByRole('button', { name: /年を振り返る/ }).click();
        await expect(page.getByRole('button', { name: '明細に戻る' })).toBeVisible();
        const band = (await page.locator('.review-years').boundingBox())!;
        const review = await searchPosition(page);
        expect(review.x).toBe(position.x);
        expect(review.left).toBe(position.left);
        expect(review.y).toBeGreaterThanOrEqual(band.y + band.height);
        expect(review.top - review.y).toBe(position.top - position.y);
        await page.getByRole('button', { name: '明細に戻る' }).click();
      }
      for (const name of ['国内株式', '投資信託']) {
        await page.getByRole('tab', { name }).click();
        await expect(surface).toBeVisible();
        expect(await searchPosition(page)).toEqual(position);
        expect((await surface.boundingBox())!.y).toBe(top);
      }
    }
  });
}

for (const width of [360, 390]) {
  test(`取引明細の全タブで件数と合計がそろい、移動と解除を押し分けられる（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await setupListMocks(page);
    const linkSize = async (link: Locator) => {
      await expect(link).toBeVisible();
      const clear = page.getByRole('search').getByRole('button', { name: '条件をクリア' });
      const box = (await link.boundingBox())!;
      expect(box.x + box.width).toBeLessThan((await clear.boundingBox())!.x);
      return link.evaluate(el => getComputedStyle(el).fontSize);
    };
    await page.goto('/assetbalance');
    const size = await linkSize(page.getByRole('link', { name: /構成比を見る/ }));
    await page.goto('/receipts');
    const positions = [];
    for (const name of ['配当・分配金', '国内株式', '投資信託']) {
      await page.getByRole('tab', { name }).click();
      await expect(listTotal(page)).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const count = page.getByTestId('receipts-search-count-mobile');
      positions.push([(await count.boundingBox())!.x, (await listTotal(page).boundingBox())!.y]);
      if (name !== '投資信託') {
        const review = page.getByRole('button', { name: /年を振り返る/ });
        expect(await linkSize(review)).toBe(size);
        if (name === '国内株式') {
          await review.click();
          const back = page.getByRole('button', { name: '明細に戻る' });
          expect(await linkSize(back)).toBe(size);
          await back.click();
        }
      }
    }
    for (const position of positions) expect(position).toEqual(positions[0]);
  });
}

for (const width of [390, 1280]) {
  test(`保存データのない一覧はタブとCSV管理への入口を残し、検索や振り返りを隠す（${width}px）`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.route('**/api/v1/**', route => route.fulfill(json(paginated([]))));
    await mockSession(page);
    await page.route('**/security-performance*', route =>
      route.fulfill(json({ ...securityPerformance(), account_rows: [], available_years: [] })));
    await page.route('**/dividend-per-share-estimates*', route => route.fulfill(json({ items: [] })));
    for (const path of ['/assetbalance', '/assetbalance/composition', '/receipts', '/performance']) {
      await page.goto(path);
      const empty = page.getByTestId('empty-state').filter({ visible: true });
      const link = empty.getByRole('link');
      await expect(link).toHaveAttribute('href', '/csv');
      await expect(empty.getByRole('heading')).toBeVisible();
      const area = (await empty.boundingBox())!;
      const button = (await link.boundingBox())!;
      expect(button.x).toBe(area.x);
      if (width >= 960) expect(button.width).toBeLessThan(area.width);
      else expect(button.width).toBe(area.width);
      await expect(page.getByRole('tab', { selected: true })).toBeVisible();
      await expect(page.getByRole('search')).toHaveCount(0);
      await expect(page.getByRole('button', { name: /年を振り返る/ })).toHaveCount(0);
      await expect(listTotal(page)).toHaveCount(0);
    }
  });
}

const screens = [
  { path: '/assetbalance?tab=fund', filters: [['口座', '特定'], ['分配金コース', '受取型']] },
  { path: '/receipts', filters: [['期間', '2026年'], ['口座', '特定'], ['商品', '国内株式']] },
  { path: '/performance', filters: [['期間', '2026年'], ['口座', '特定'], ['保有状況', '保有中']] },
];

for (const { path, filters } of screens) {
  test(`全条件の選択・個別解除・一括解除で検索と表が動かない（${path}）`, async ({ page }) => {
    await page.setViewportSize({ width: 1152, height: 800 });
    await page.clock.setFixedTime(new Date('2026-12-10T03:00:00Z'));
    await setupMocks(page);
    await page.route('**/security-performance*', route => route.fulfill(json(securityPerformance('2026'))));
    await page.goto(path);
    const search = page.getByRole('search');
    const dialog = page.getByRole('dialog');
    const clear = search.getByRole('button', { name: '条件をクリア' });
    const field = (name: string) => search.getByRole('button', { name: new RegExp('^' + name + ' ') });
    const table = page.getByRole('table');
    await expect(table).toBeVisible();
    if (path === '/performance') await clear.click();
    await expect(clear).toBeDisabled();
    await expect(field('口座')).toBeEnabled();
    await page.evaluate(() => document.fonts.ready);
    const layout = async () => ({
      input: await search.getByRole('searchbox').boundingBox(),
      count: await search.locator('.receipts-search-count').boundingBox(),
      clear: await clear.boundingBox(),
      fields: await Promise.all(filters.map(([name]) => field(name).boundingBox())),
      table: (await table.boundingBox())!.y,
    });
    const initial = await layout();
    const choose = async (name: string, value: string) => {
      const trigger = field(name);
      await trigger.click();
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      if (name === '期間' && value !== 'すべて') {
        await dialog.getByRole('button', { name: '年', exact: true }).click();
        await dialog.getByRole('combobox', { name: '年', exact: true }).selectOption('2026');
      } else {
        await dialog.getByRole('button', { name: value, exact: true }).click();
      }
      if (name === '期間') {
        await dialog.getByRole('button', { name: 'この期間で絞る' }).click();
      } else if (name !== '商品') {
        await page.keyboard.press('Escape');
        await expect(trigger).toBeFocused();
      }
      await expect(trigger).toHaveAttribute('aria-expanded', 'false');
      await expect(trigger).toHaveAccessibleName(name + ' ' + value);
      expect(await layout()).toEqual(initial);
    };
    for (const [name, value] of filters) await choose(name, value);
    for (const [name, value] of filters) {
      await choose(name, 'すべて');
      for (const [other, selected] of filters) {
        if (other !== name) await expect(field(other)).toHaveAccessibleName(other + ' ' + selected);
      }
      await choose(name, value);
    }
    await clear.click();
    for (const [name] of filters) await expect(field(name)).toHaveAccessibleName(name + ' すべて');
    await expect(clear).toBeDisabled();
    expect(await layout()).toEqual(initial);
  });
}

test('メニューの各画面に読み上げ用のページ名が1つだけある', async ({ page }) => {
  await setupMocks(page);
  await page.route('**/security-performance*', route => route.fulfill(json(securityPerformance())));
  await page.route('**/csv-kinds/stats', route => route.fulfill(json({ kinds: [] })));
  for (const path of ['/assetbalance', '/receipts', '/performance', '/search', '/csv']) {
    await page.goto(path);
    const active = page.getByRole('navigation').locator('a[aria-current="page"]');
    await expect(active).toBeVisible();
    await expect(page.locator('h1')).toHaveCount(1);
    await expect(page.getByRole('heading', { level: 1 })).toHaveAccessibleName(await active.innerText());
  }
});

test.describe('資産管理と取引明細のページの骨格', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('縦の順番が同じで、段どうしの間隔もそろう', async ({ page }) => {
    await setupMocks(page);

    await page.goto('/assetbalance');
    await page.getByTestId('asset-kind-tab-stock').click();
    await expect(listTotal(page)).toBeVisible();
    const asset = await measureSkeleton(page, ASSET_SELECTORS);

    await page.goto('/receipts');
    await expect(listTotal(page)).toBeVisible();
    const receipt = await measureSkeleton(page, RECEIPT_SELECTORS);

    // 段の順番は上下に並ぶ(上の段が下の段より上にある)
    for (const skeleton of [asset, receipt]) {
      for (let index = 1; index < skeleton.tops.length; index += 1) {
        expect(
          skeleton.tops[index],
          `段${index}は段${index - 1}より下にある`,
        ).toBeGreaterThan(skeleton.tops[index - 1]);
      }
    }

    // 段どうしの間隔が両画面で同じ(差 2px 以内)
    const gaps = (skeleton: Skeleton) =>
      skeleton.tops.slice(1).map((top, index) => top - skeleton.bottoms[index]);
    const assetGaps = gaps(asset);
    const receiptGaps = gaps(receipt);
    expect(assetGaps.length).toBe(receiptGaps.length);
    for (let index = 0; index < assetGaps.length; index += 1) {
      expect(
        Math.abs(assetGaps[index] - receiptGaps[index]),
        `段${index + 1}と段${index + 2}の間隔`,
      ).toBeLessThanOrEqual(2);
    }

    // 各段の左端がそろう(タブ行がページの枠からはみ出さない。差 2px 以内)
    for (const [name, skeleton] of [
      ['資産管理', asset],
      ['取引明細', receipt],
    ] as const) {
      for (const [index, left] of skeleton.lefts.entries()) {
        expect(
          Math.abs(left - skeleton.lefts[0]),
          `${name}の段${index + 1}の左端`,
        ).toBeLessThanOrEqual(2);
      }
    }
  });

  test('タイトル横に件数は出さず、件数行に出す', async ({ page }) => {
    await setupMocks(page);

    for (const path of ['/assetbalance', '/receipts']) {
      await page.goto(path);
      const title = page.locator('h1.page-frame-title');
      await expect(title).toBeVisible();
      await expect(page.getByTestId('page-title-count')).toHaveCount(0);
    }

    // 資産管理は件数行に件数が出る
    await page.goto('/assetbalance?tab=stock');
    await expect(page.getByTestId('asset-search-count')).toContainText(
      '2件 / 2件',
    );

    // 取引明細の件数も検索領域に出る
    await page.goto('/receipts');
    await expect(page.getByRole('search', { name: '取引明細の検索' })).toContainText(
      '30件 / 30件',
    );
  });

  test('絞り込みと解除で検索欄の件数だけが変わる', async ({ page }) => {
    await setupMocks(page);

    await page.goto('/assetbalance?tab=stock');
    await expect(listTotal(page)).toBeVisible();
    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('asset-search-count')).toContainText('2件 / 2件');

    await page.getByTestId('asset-search-input-pc').fill('精密');
    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('asset-search-count')).toContainText('1件 / 2件');

    await page.getByTestId('asset-search-clear').click();
    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('asset-search-count')).toContainText('2件 / 2件');

    await page.goto('/receipts');
    await expect(listTotal(page)).toBeVisible();
    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('receipts-search-count')).toContainText(
      '30件 / 30件',
    );

    await page.getByRole('button', { name: /^口座 / }).click();
    const dialog = page.getByRole('dialog', { name: '口座を選ぶ' });
    await expect(dialog).toBeVisible();
    await dialog.getByRole('button', { name: '特定', exact: true }).click();
    await dialog.getByRole('button', { name: '閉じる' }).click();
    await expect(dialog).toBeHidden();

    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('receipts-search-count')).toContainText(
      '15件 / 30件',
    );

    await page.getByRole('button', { name: '条件をクリア' }).click();
    await expect(page.getByTestId('page-filtering-count')).toHaveCount(0);
    await expect(page.getByTestId('receipts-search-count')).toContainText(
      '30件 / 30件',
    );
  });

  test('検索欄は入力のたびに作り直されない(文字ごとに打っても入力が続けられる)', async ({
    page,
  }) => {
    await setupMocks(page);

    await page.goto('/assetbalance');
    await expect(listTotal(page)).toBeVisible();
    const assetInput = page.getByTestId('asset-search-input-pc');
    await assetInput.click();
    await page.keyboard.type('精密');
    await expect(assetInput).toHaveValue('精密');

    await page.goto('/receipts');
    await expect(listTotal(page)).toBeVisible();
    const receiptInput = page
      .getByRole('search', { name: '取引明細の検索' })
      .getByPlaceholder('銘柄名・コード');
    await receiptInput.click();
    await page.keyboard.type('9901');
    await expect(receiptInput).toHaveValue('9901');
  });
});
