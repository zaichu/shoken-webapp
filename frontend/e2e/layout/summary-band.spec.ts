import type { BrowserContext, Locator, Page } from '@playwright/test';
import { expect, test, json, paginated, MOCK_USER, mockSession } from '../support/test';

const STOCKS = Array.from({ length: 30 }, (_, i) => ({
  id: `asset-balance-${i}`,
  created_at: '2026-01-01T00:00:00Z',
  security_code: `99${String(10 + i).padStart(2, '0')}`,
  security_name: `架空商事株式会社${i + 1}`,
  shares: 100,
  average_purchase_price: 96166,
  total_purchase_amount: 9616666,
  current_price: 125743,
  daily_change: -41152,
  market_value: 12574300,
  profit_loss_rate: 30.8,
  account: '特定',
  price_as_of: '2026-10-21',
}));

const FUNDS = Array.from({ length: 30 }, (_, i) => ({
  id: `fund-balance-${i}`,
  created_at: '2026-01-01T00:00:00Z',
  fund_name: '架空インデックス全世界株式ファンド（オール・ワールド）',
  dividends_course: null,
  account: '特定',
  shares: 10000,
  average_purchase_price: 18000,
  total_purchase_amount: 18000000,
  base_price: 21000,
  base_price_day_change: null,
  base_price_month_change: null,
  market_value: 21000000,
  profit_loss: 3000000,
  profit_loss_rate: 16.6,
  total_return: null,
  price_as_of: '2026-10-21',
  price_source: 'api',
  nav_is_latest: true,
  expected_nav_date: null,
}));

const DOMESTIC = Array.from({ length: 30 }, (_, i) => ({
  id: `domestic-${i}`,
  trade_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  settlement_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  security_code: `99${String(10 + i).padStart(2, '0')}`,
  security_name: `架空商事株式会社${i + 1}`,
  account: '特定',
  shares: 1000,
  asked_price: 125743,
  proceeds: 125743000,
  purchase_price: 96166,
  realized_profit_and_loss: 29577000,
  taxes: 7432000,
  realized_profit_and_loss_after_tax: 22145000,
  created_at: '2026-05-10T00:00:00Z',
}));

const MUTUALFUNDS = Array.from({ length: 30 }, (_, i) => ({
  id: `mutualfund-${i}`,
  trade_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  settlement_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  fund_name: '架空インデックス全世界株式ファンド（オール・ワールド）',
  account: '特定',
  shares: 100000,
  exchange_rate: 1,
  cancellation_unit_price_yen: 21000,
  cancellation_amount_yen: 210000000,
  average_acquisition_price_yen: 18000,
  dividends: '0',
  realized_profit_and_loss: 29577000,
  taxes: 7432000,
  realized_profit_and_loss_after_tax: 22145000,
  created_at: '2026-04-02T00:00:00Z',
}));

const DIVIDENDS = Array.from({ length: 30 }, (_, i) => ({
  id: `dividend-${i}`,
  user_id: MOCK_USER.id,
  settlement_date: `2026-09-${String((i % 28) + 1).padStart(2, '0')}`,
  product: '国内株式',
  account: '特定',
  security_code: `99${String(10 + i).padStart(2, '0')}`,
  security_name: `架空商事株式会社${i + 1}`,
  unit_price: 1257,
  shares: 1000,
  dividends_before_tax: 12574300,
  taxes: 3143575,
  net_amount_received: 9430725,
  created_at: '2026-03-01T00:00:00Z',
}));

async function mockApi(context: BrowserContext) {
  await context.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(context);
  await context.route(/\/api\/v1\/asset-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(STOCKS))),
  );
  await context.route(/\/api\/v1\/fund-balances(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(FUNDS))),
  );
  await context.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DIVIDENDS))),
  );
  await context.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(DOMESTIC))),
  );
  await context.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(MUTUALFUNDS))),
  );
  await context.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(
      json({
        items: STOCKS.map((row) => ({
          security_code: row.security_code,
          dividend_per_share: 5000,
          status: 'ok',
          is_stale: false,
        })),
      }),
    ),
  );
}

type BandItem = {
  label: string;
  labelTop: number;
  valueBottom: number;
  labelColor: string;
  labelFontSize: string;
  valueFontSizes: string[];
};

// 帯の項目ごとのラベル位置・数字の下端・見た目を測る
async function bandItems(page: Page, selector: string): Promise<BandItem[]> {
  return page.evaluate((sel) => {
    const band = document.querySelector(sel);
    if (!band) {
      throw new Error(`帯が見つかりません: ${sel}`);
    }
    return [...band.querySelectorAll('.summary-item')]
      .filter((item) => {
        const rect = (item as HTMLElement).getBoundingClientRect();
        return rect.width > 0 && rect.height > 0;
      })
      .map((item) => {
      const label = item.querySelector('dt');
      const value = item.querySelector('dd');
      if (!label || !value) {
        throw new Error('ラベルか数字がない項目があります');
      }
      const labelRect = label.getBoundingClientRect();
      const valueRect = value.getBoundingClientRect();
      const labelStyle = getComputedStyle(label);
      const valueStyle = getComputedStyle(value);
      // 補足(率など)も同じ行の数字なので、まとめて大きさを見る
      const valueFontSizes = [
        valueStyle.fontSize,
        ...[...value.querySelectorAll('*')].map(
          (child) => getComputedStyle(child).fontSize,
        ),
      ];
      return {
        label: (label.textContent ?? '').trim(),
        labelTop: labelRect.top,
        valueBottom: valueRect.bottom,
        labelColor: labelStyle.color,
        labelFontSize: labelStyle.fontSize,
        valueFontSizes,
      };
    });
  }, selector);
}

// スマホの行は数字の右端が行の右端にそろい、帯の枠からはみ出さない
async function expectRowsRightAligned(root: Locator) {
  const rights = await root.locator('.summary-band-rows .summary-item dd').evaluateAll((nodes) =>
    nodes.map((node) => {
      const parent = node.parentElement?.getBoundingClientRect();
      const rect = node.getBoundingClientRect();
      return { right: rect.right, parentRight: parent?.right ?? 0, left: rect.left, parentLeft: parent?.left ?? 0 };
    }),
  );
  expect(rights.length).toBeGreaterThan(0);
  for (const item of rights) {
    expect(Math.abs(item.right - item.parentRight)).toBeLessThanOrEqual(1);
    expect(item.left).toBeGreaterThanOrEqual(item.parentLeft - 1);
  }
}

// 帯は段ごとに並べる。段の中の項目でラベル行と数字の基準線をそろえる
function expectBandAligned(items: BandItem[]) {
  expect(items.length).toBeGreaterThan(1);
  const rows = new Map<number, BandItem[]>();
  for (const item of items) {
    const key = Math.round(item.labelTop);
    const group = rows.get(key);
    if (group) {
      group.push(item);
    } else {
      rows.set(key, [item]);
    }
  }
  for (const [labelTop, row] of rows) {
    for (const item of row) {
      // ラベルの上端が同じ段の中でそろっている
      expect(
        Math.abs(item.labelTop - labelTop),
        `ラベル「${item.label}」の上端`,
      ).toBeLessThanOrEqual(1);
    }
    const bottoms = row.map((item) => item.valueBottom);
    // 数字は大きさが違っても下端(基準線)がそろう
    expect(
      Math.max(...bottoms) - Math.min(...bottoms),
      `段「${row.map((item) => item.label).join('・')}」の数字の下端`,
    ).toBeLessThanOrEqual(2);
  }
  // ラベルの見た目(大きさ・色)は全項目で同じ
  const labelColors = new Set(items.map((item) => item.labelColor));
  expect([...labelColors]).toHaveLength(1);
  const labelFontSizes = new Set(items.map((item) => item.labelFontSize));
  expect([...labelFontSizes]).toHaveLength(1);
  // 数字の大きさは主と従と補足(率など)の3種類までで、補足は主の数字を上回らない
  const valueFontSizes = new Set(items.flatMap((item) => item.valueFontSizes));
  expect(valueFontSizes.size).toBeLessThanOrEqual(3);
  for (const item of items) {
    const sizes = item.valueFontSizes.map(Number.parseFloat);
    expect(
      Math.max(...sizes),
      `項目「${item.label}」の補足の大きさ`,
    ).toBe(sizes[0]);
  }
}

const ASSET_BAND = '[data-testid="asset-portfolio-summary"]';
const HOME_BAND = '[data-testid="home-overview"]';
const RECEIPTS_BAND = '[data-testid="receipt-summary-strip"]';

async function selectReceiptTab(page: Page, name: string) {
  const tab = page.getByRole('tab', { name });
  await tab.click();
  await expect(tab).toHaveAttribute('aria-selected', 'true');
}

// PC の集計の縦線と並び(#1946)。位置だけで確かめ、色・クラス名は固定しない
type DividerItem = {
  label: string;
  top: number;
  boxLeft: number;
  boxRight: number;
  contentLeft: number;
  contentRight: number;
  dividerLeft: number;
  dividerRight: number;
};

async function dividerItems(
  page: Page,
  selector: string,
): Promise<DividerItem[]> {
  return page.evaluate((sel) => {
    const band = document.querySelector(sel);
    if (!band) {
      throw new Error(`帯が見つかりません: ${sel}`);
    }
    return [...band.querySelectorAll('.summary-item')]
      .filter((item) => {
        const rect = (item as HTMLElement).getBoundingClientRect();
        return rect.width > 0 && rect.height > 0;
      })
      .map((item) => {
        const element = item as HTMLElement;
        const rect = element.getBoundingClientRect();
        const style = getComputedStyle(element);
        const texts = [...element.querySelectorAll('dt, dd')].map((node) =>
          (node as HTMLElement).getBoundingClientRect(),
        );
        return {
          label: (element.querySelector('dt')?.textContent ?? '').trim(),
          top: rect.top,
          boxLeft: rect.left,
          boxRight: rect.right,
          contentLeft: Math.min(...texts.map((r) => r.left)),
          contentRight: Math.max(...texts.map((r) => r.right)),
          dividerLeft: Number.parseFloat(style.borderLeftWidth),
          dividerRight: Number.parseFloat(style.borderRightWidth),
        };
      });
  }, selector);
}

// 線は項目の間だけに1本ずつあり、線の左右の余白が同じ。全項目は同じ並びに詰める
function expectDividersAligned(items: DividerItem[]) {
  expect(items.length).toBeGreaterThan(1);
  const rows = new Map<number, DividerItem[]>();
  for (const item of items) {
    const key = Math.round(item.top);
    const group = rows.get(key);
    if (group) {
      group.push(item);
    } else {
      rows.set(key, [item]);
    }
  }
  for (const row of rows.values()) {
    row.sort((a, b) => a.boxLeft - b.boxLeft);
    expect(row[0].contentLeft).toBe(row[0].boxLeft);
    for (const item of row) {
      // 中身のない項目は出さない
      expect(item.label.length).toBeGreaterThan(0);
    }
    // 行頭の左・行末の右に線はない
    expect(row[0].dividerLeft).toBe(0);
    for (const item of row) {
      expect(item.dividerRight).toBe(0);
    }
    const gaps: number[] = [];
    for (let index = 1; index < row.length; index += 1) {
      const prev = row[index - 1];
      const next = row[index];
      // 項目の間の線は1本だけ
      expect(next.dividerLeft).toBeGreaterThan(0);
      const dividerCenter = next.boxLeft + next.dividerLeft / 2;
      const gapLeft = dividerCenter - prev.contentRight;
      const gapRight = next.contentLeft - dividerCenter;
      // 線の左右の余白は同じ
      expect(Math.abs(gapLeft - gapRight)).toBeLessThanOrEqual(1);
      gaps.push(next.contentLeft - prev.contentRight);
    }
    // 離して置く項目があると余白がばらつく
    if (gaps.length > 1) {
      expect(Math.max(...gaps) - Math.min(...gaps)).toBeLessThanOrEqual(2);
    }
  }
}

for (const width of [1280, 1440, 1920]) {
  test.describe(`集計の縦線と並び 幅 ${width}`, () => {
    test.use({ viewport: { width, height: 800 } });

    test('資産管理の3タブ', async ({ page, context }) => {
      await mockApi(context);
      await page.goto('/assetbalance');
      for (const tab of ['国内株式', '投資信託', 'すべて']) {
        await page.getByRole('tab', { name: tab }).click();
        await expect(page.getByTestId('asset-portfolio-summary')).toBeVisible();
        expectDividersAligned(await dividerItems(page, ASSET_BAND));
      }
    });

    test('ホーム', async ({ page, context }) => {
      await mockApi(context);
      await page.goto('/');
      await expect(page.getByTestId('home-overview')).toBeVisible();
      expectDividersAligned(await dividerItems(page, HOME_BAND));
    });

    test('取引明細の3タブ', async ({ page, context }) => {
      await mockApi(context);
      await page.goto('/receipts');
      for (const tab of ['配当金', '国内株式', '投資信託']) {
        await selectReceiptTab(page, tab);
        await expect(page.getByTestId('receipt-summary-strip')).toBeVisible();
        expectDividersAligned(await dividerItems(page, RECEIPTS_BAND));
      }
    });
  });
}

type ValueBox = {
  label: string;
  top: number;
  left: number;
  right: number;
};

async function bandValueBoxes(
  page: Page,
  selector: string,
): Promise<ValueBox[]> {
  return page.evaluate((sel) => {
    const band = document.querySelector(sel);
    if (!band) {
      throw new Error(`帯が見つかりません: ${sel}`);
    }
    return [...band.querySelectorAll('.summary-band-rows .summary-item')]
      .map((item) => {
        const element = item as HTMLElement;
        const itemRect = element.getBoundingClientRect();
        const dd = element.querySelector('dd');
        const parts = dd
          ? [...dd.querySelectorAll('*')]
              .map((node) => (node as HTMLElement).getBoundingClientRect())
              .filter((rect) => rect.width > 0 && rect.height > 0)
          : [];
        const edges = parts.length > 0 ? parts : [itemRect];
        return {
          label: (element.querySelector('dt')?.textContent ?? '').trim(),
          top: itemRect.top,
          left: Math.min(...edges.map((rect) => rect.left)),
          right: Math.max(...edges.map((rect) => rect.right)),
        };
      })
      .filter((box) => box.right > box.left);
  }, selector);
}

function expectValuesNotOverlapped(boxes: ValueBox[]) {
  expect(boxes.length).toBeGreaterThan(1);
  const rows = new Map<number, ValueBox[]>();
  for (const box of boxes) {
    const key = Math.round(box.top);
    const group = rows.get(key);
    if (group) {
      group.push(box);
    } else {
      rows.set(key, [box]);
    }
  }
  for (const row of rows.values()) {
    row.sort((a, b) => a.left - b.left);
    for (let index = 1; index < row.length; index += 1) {
      const prev = row[index - 1];
      const next = row[index];
      expect(
        prev.right,
        `「${prev.label}」の値が「${next.label}」の値と重ならない`,
      ).toBeLessThanOrEqual(next.left + 1);
    }
  }
}

/// 縦並びの崩れは重なりではなく枠外へのはみ出しで出るため、行数と枠への収まりの両方を見る
async function bandValueLineCounts(
  page: Page,
  selector: string,
): Promise<
  Array<{
    label: string;
    lines: number;
    fits: boolean;
    clear: boolean;
    numeralsInside: boolean;
    textInside: boolean;
  }>
> {
  return page.evaluate((sel) => {
    const band = document.querySelector(sel);
    if (!band) {
      throw new Error(`帯が見つかりません: ${sel}`);
    }
    const bandRect = band.getBoundingClientRect();
    return [...band.querySelectorAll('.summary-band-rows .summary-item')]
      .map((item) => {
        const element = item as HTMLElement;
        const dd = element.querySelector('dd');
        const ddRect = dd?.getBoundingClientRect();
        const labelRect = element.querySelector('dt')?.getBoundingClientRect();
        const numerals = [...element.querySelectorAll('.summary-value .numerals')]
          .map((node) => node as HTMLElement)
          .filter((target) => target.getBoundingClientRect().width > 0);
        const counts = numerals
          .map((target) => {
            const rect = target.getBoundingClientRect();
            const lineHeight = Number.parseFloat(
              getComputedStyle(target).lineHeight,
            );
            if (!Number.isFinite(lineHeight) || lineHeight <= 0) {
              return 0;
            }
            return Math.max(1, Math.round(rect.height / lineHeight));
          })
          .filter((count) => count > 0);
        const numeralsInside =
          ddRect === undefined ||
          numerals.every((target) => {
            const rect = target.getBoundingClientRect();
            return (
              rect.left >= ddRect.left - 1 && rect.right <= ddRect.right + 1
            );
          });
        const textInside =
          ddRect === undefined ||
          numerals.every((target) => {
            const range = document.createRange();
            range.selectNodeContents(target);
            const rect = range.getBoundingClientRect();
            range.detach();
            return (
              rect.width <= 0 ||
              (rect.left >= ddRect.left - 1 && rect.right <= ddRect.right + 1)
            );
          });
        return {
          label: (element.querySelector('dt')?.textContent ?? '').trim(),
          lines: Math.max(0, ...counts),
          textInside,
          fits:
            ddRect === undefined ||
            (ddRect.left >= bandRect.left - 1 &&
              ddRect.right <= bandRect.right + 1),
          clear:
            labelRect === undefined ||
            ddRect === undefined ||
            labelRect.right <= ddRect.left + 1,
          numeralsInside,
        };
      })
      .filter((row) => row.lines > 0);
  }, selector);
}

for (const width of [1280, 390]) {
  test.describe(`幅 ${width}`, () => {
    test.use({ viewport: { width, height: width === 390 ? 844 : 800 } });

    test('資産管理の3タブの帯はラベル行と数字の基準線がそろう', async ({
      page,
      context,
    }) => {
      await mockApi(context);
      await page.goto('/assetbalance');
      for (const tab of ['国内株式', '投資信託', 'すべて']) {
        await page.getByRole('tab', { name: tab }).click();
        const band = page.getByTestId('asset-portfolio-summary');
        await expect(band).toBeVisible();
        expectBandAligned(await bandItems(page, ASSET_BAND));
      }
    });

    test('ホームの帯はラベル行と数字の基準線がそろう', async ({
      page,
      context,
    }) => {
      await mockApi(context);
      await page.goto('/');
      await expect(page.getByTestId('home-overview')).toBeVisible();
      expectBandAligned(await bandItems(page, HOME_BAND));
    });

    test('取引明細の3タブの帯はラベル行と数字の基準線がそろう', async ({
      page,
      context,
    }) => {
      await mockApi(context);
      await page.goto('/receipts');
      for (const tab of ['配当金', '国内株式', '投資信託']) {
        await selectReceiptTab(page, tab);
        await expect(page.getByTestId('receipt-summary-strip')).toBeVisible();
        expectBandAligned(await bandItems(page, RECEIPTS_BAND));
      }
    });

    test('スマホの集計帯で隣の表示値と重ならない', async ({
      page,
      context,
    }) => {
      if (width !== 390) {
        return;
      }
      await mockApi(context);
      await page.goto('/');
      const homeBand = page.getByTestId('home-overview');
      await expect(homeBand).toBeVisible();
      await expect(homeBand).toHaveAttribute('aria-busy', 'false');
      expectValuesNotOverlapped(await bandValueBoxes(page, HOME_BAND));
      await page.goto('/assetbalance');
      for (const tab of ['国内株式', '投資信託', 'すべて']) {
        await page.getByRole('tab', { name: tab }).click();
        await expect(page.getByTestId('asset-portfolio-summary')).toBeVisible();
        expectValuesNotOverlapped(await bandValueBoxes(page, ASSET_BAND));
      }
      await page.goto('/receipts');
      for (const tab of ['配当金', '国内株式', '投資信託']) {
        await selectReceiptTab(page, tab);
        await expect(page.getByTestId('receipt-summary-strip')).toBeVisible();
        expectValuesNotOverlapped(await bandValueBoxes(page, RECEIPTS_BAND));
      }
    });

    test('スマホの集計帯の値は途中で改行しない', async ({
      page,
      context,
    }) => {
      if (width !== 390) {
        return;
      }
      await mockApi(context);
      await page.goto('/');
      const homeBand = page.getByTestId('home-overview');
      await expect(homeBand).toBeVisible();
      await expect(homeBand).toHaveAttribute('aria-busy', 'false');
      {
        const rows = await bandValueLineCounts(page, HOME_BAND);
        expect(rows.length).toBeGreaterThan(0);
        for (const row of rows) {
          expect(row.lines, `「${row.label}」の値は1行`).toBe(1);
          expect(row.fits, `「${row.label}」の値は帯に収まる`).toBe(true);
          expect(row.clear, `「${row.label}」のラベルと値は重ならない`).toBe(true);
          expect(row.numeralsInside, `「${row.label}」の数字は値の枠に収まる`).toBe(true);
          expect(row.textInside, `「${row.label}」の文字は値の枠に収まる`).toBe(true);
        }
      }
      await page.goto('/assetbalance');
      for (const tab of ['国内株式', '投資信託', 'すべて']) {
        await page.getByRole('tab', { name: tab }).click();
        await expect(page.getByTestId('asset-portfolio-summary')).toBeVisible();
        {
          const rows = await bandValueLineCounts(page, ASSET_BAND);
          expect(rows.length).toBeGreaterThan(0);
          for (const row of rows) {
            expect(row.lines, `「${row.label}」の値は1行`).toBe(1);
            expect(row.fits, `「${row.label}」の値は帯に収まる`).toBe(true);
            expect(row.clear, `「${row.label}」のラベルと値は重ならない`).toBe(true);
            expect(row.numeralsInside, `「${row.label}」の数字は値の枠に収まる`).toBe(true);
            expect(row.textInside, `「${row.label}」の文字は値の枠に収まる`).toBe(true);
          }
        }
      }
      await page.goto('/receipts');
      for (const tab of ['配当金', '国内株式', '投資信託']) {
        await selectReceiptTab(page, tab);
        await expect(page.getByTestId('receipt-summary-strip')).toBeVisible();
        {
          const rows = await bandValueLineCounts(page, RECEIPTS_BAND);
          expect(rows.length).toBeGreaterThan(0);
          for (const row of rows) {
            expect(row.lines, `「${row.label}」の値は1行`).toBe(1);
            expect(row.fits, `「${row.label}」の値は帯に収まる`).toBe(true);
            expect(row.clear, `「${row.label}」のラベルと値は重ならない`).toBe(true);
            expect(row.numeralsInside, `「${row.label}」の数字は値の枠に収まる`).toBe(true);
            expect(row.textInside, `「${row.label}」の文字は値の枠に収まる`).toBe(true);
          }
        }
      }
    });

    test('スマホの帯は全行が最初から見え、数字が右端にそろい、はみ出さない', async ({
      page,
      context,
    }) => {
      if (width !== 390) {
        return;
      }
      await mockApi(context);
      const cases: Array<{ url: string; band: string; labels: string[] }> = [
        {
          url: '/',
          band: HOME_BAND,
          labels: ['評価額', '評価損益', '前日比(合計)', '年間予想配当(税引前)', '取得総額'],
        },
        {
          url: '/assetbalance?tab=stock',
          band: ASSET_BAND,
          labels: ['評価額', '評価損益', '前日比(合計)', '年間予想配当(税引前)', '取得額利回り', '取得総額'],
        },
      ];
      for (const { url, band, labels } of cases) {
        await page.goto(url);
        const root = page.locator(band);
        await expect(root).toBeVisible();
        await expect(root.getByRole('button')).toHaveCount(0);
        const rows = root.locator('.summary-item');
        await expect(rows).toHaveCount(labels.length);
        await expect(root.getByRole('term')).toHaveCount(labels.length);
        for (const [index, label] of labels.entries()) {
          await expect(rows.nth(index).locator('dt')).toContainText(label);
        }
        await expectRowsRightAligned(root);
      }
      await page.goto('/receipts');
      for (const [tab, expected] of [
        ['配当金', ['配当金(税引前)', '税額']],
        ['国内株式', ['実現損益(税引前)', '税額']],
        ['投資信託', ['実現損益(税引前)', '税額']],
      ] as Array<[string, string[]]>) {
        await selectReceiptTab(page, tab);
        const root = page.locator(RECEIPTS_BAND);
        await expect(root).toBeVisible();
        await expect(root.locator('dt')).toHaveCount(3);
        const texts = await root.getByRole('term').allTextContents();
        expect(texts.map((text) => text.trim()).slice(-2)).toEqual(expected);
        await expectRowsRightAligned(root);
      }
    });
  });
}
