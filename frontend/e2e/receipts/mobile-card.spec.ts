import type { Page } from '@playwright/test';
import { expect, test, paginated, mockSession } from '../support/test';
import { expectAmountFits } from '../support/layout';

test.use({ viewport: { width: 390, height: 844 } });

const DIVIDEND = {
  id: '00000000-0000-0000-0000-000000000001',
  settlement_date: '2024-03-01',
  product: '特定口座',
  account: 'SBI証券',
  security_code: '9904',
  security_name: '架空自動車',
  unit_price: 30.0,
  shares: 100,
  dividends_before_tax: 3000,
  taxes: 609,
  net_amount_received: 2391,
  created_at: '2024-03-01T00:00:00Z',
};

const FUND = {
  id: '00000000-0000-0000-0000-000000000005',
  trade_date: '2024-02-01',
  settlement_date: '2024-02-03',
  fund_name: '架空インデックス 全世界株式(オール・ワールド)',
  account: 'NISA',
  shares: 1000,
  exchange_rate: 1,
  cancellation_unit_price_yen: 20000,
  cancellation_amount_yen: 20000,
  average_acquisition_price_yen: 18000,
  realized_profit_and_loss: 2000,
  taxes: 406,
  realized_profit_and_loss_after_tax: 1594,
  created_at: '2024-02-01T00:00:00Z',
};

const DOMESTIC = {
  id: '00000000-0000-0000-0000-000000000004',
  trade_date: '2024-02-01',
  settlement_date: '2024-02-03',
  account: '特定口座',
  security_code: '9905',
  security_name: '架空ゲーム',
  shares: 10,
  asked_price: 5000,
  proceeds: 55000,
  purchase_price: 5000,
  realized_profit_and_loss: 5000,
  taxes: 1015,
  realized_profit_and_loss_after_tax: 3985,
  created_at: '2024-02-01T00:00:00Z',
};

async function mockApi(page: Page, domestic = [DOMESTIC]) {
  await page.route(/\/api\/v1\//, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(paginated([])),
    }),
  );
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(paginated([DIVIDEND])),
    }),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(paginated(domestic)),
    }),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(paginated([FUND])),
    }),
  );
}

for (const standard of [16, 32]) {
  test(`大きな損失でも月小計と各明細の金額が切れず、銘柄名と重ならない（${standard}px）`, async ({ page }) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Page.setFontSizes', { fontSizes: { standard } });
    const losses = [-123_456_789, -1_000_000_000];
    await mockApi(page, losses.map((loss, i) => ({
      ...DOMESTIC,
      id: String(i),
      trade_date: `2024-12-0${i + 1}`,
      settlement_date: '2024-12-04',
      security_name: i ? '架空エレクトロニクスホールディングス' : DOMESTIC.security_name,
      realized_profit_and_loss: loss,
      taxes: 0,
      realized_profit_and_loss_after_tax: loss,
    })));
    await page.goto('/receipts?tab=stock');
    const list = page.getByTestId('receipt-card-list');
    const subtotal = list.locator('.list-group-summary .numerals');
    await expect(subtotal).toHaveText('−¥1,123,456,789');
    const cards = list.getByTestId('receipt-card');
    await expect(cards.locator('.list-row-primary')).toHaveText(['−¥1,000,000,000', '−¥123,456,789']);
    for (const width of [320, 360, 390]) {
      await page.setViewportSize({ width, height: 844 });
      await expectAmountFits(subtotal);
      for (const card of await cards.all()) {
        const amount = card.locator('.list-row-primary .numerals');
        await expectAmountFits(amount);
        const overlaps = await amount.evaluate((el) => {
          const range = document.createRange();
          range.selectNodeContents(el);
          const text = range.getBoundingClientRect();
          const neighbors = el.closest('button')!.querySelectorAll('.list-row-name');
          return [...neighbors].some((neighbor) => {
            const box = neighbor.getBoundingClientRect();
            return box.left < text.right && box.right > text.left &&
              box.top < text.bottom && box.bottom > text.top;
          });
        });
        expect(overlaps).toBe(false);
      }
    }
  });
}

test('スマホの一覧では長いファンド名を1行に省略し、詳細で全文を読める', async ({ page }) => {
  await mockApi(page);
  await page.goto('/receipts');

  const cardList = page.getByTestId('receipt-card-list');
  await expect(cardList).toBeVisible();
  const listBox = await cardList.boundingBox();
  expect(listBox, '一覧の幅').not.toBeNull();
  expect(listBox!.x).toBeGreaterThanOrEqual(0);
  expect(listBox!.x + listBox!.width).toBeLessThanOrEqual(390 + 1);

  await page.getByRole('tab', { name: /投資信託/ }).click();
  const name = cardList.locator('.list-row-name').first();
  await expect(name).toBeVisible();
  await expect(name).toHaveText(FUND.fund_name);
  const nameBox = await name.boundingBox();
  expect(nameBox, 'ファンド名ボタンの幅').not.toBeNull();
  expect(nameBox!.x).toBeGreaterThanOrEqual(listBox!.x - 1);
  expect(nameBox!.x + nameBox!.width).toBeLessThanOrEqual(listBox!.x + listBox!.width + 1);

  const lines = await name.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    return new Set(
      [...range.getClientRects()].map((rect) => Math.round(rect.top)),
    ).size;
  });
  expect(lines).toBe(1);
  await name.click();
  await expect(page.getByTestId('receipt-detail-dialog').getByText(FUND.fund_name)).toBeVisible();
});

test('文字拡大時も長い投信名の明細を最後まで読んで閉じられる', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Page.setFontSizes', { fontSizes: { standard: 32 } });
  await mockApi(page);
  const fund = { ...FUND, fund_name: FUND.fund_name.repeat(4) };
  await page.route('**/api/v1/mutual-fund-transactions*', route =>
    route.fulfill({ json: paginated([fund]) }),
  );
  await page.goto('/receipts?tab=fund');
  for (const width of [360, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await page.getByTestId('receipt-row-button').first().click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('heading')).toContainText(fund.fund_name);
    await dialog.hover();
    await page.mouse.wheel(0, 3000);
    await expect(dialog.getByTestId('detail-dialog-close')).toBeInViewport({ ratio: 1 });
    await expect(dialog.locator('dd').last()).toBeInViewport({ ratio: 1 });
    expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await dialog.getByTestId('detail-dialog-close').click();
    await expect(dialog).toBeHidden();
  }
});

test('マイナスの損益は符号と色を保つ', async ({ page }) => {
  await mockApi(page);
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(
        paginated([
          {
            ...DOMESTIC,
            realized_profit_and_loss: -5000,
            taxes: 0,
            realized_profit_and_loss_after_tax: -5000,
          },
        ]),
      ),
    }),
  );
  await page.goto('/receipts');
  await page.getByRole('tab', { name: '国内株式' }).click();

  const card = page
    .getByTestId('receipt-card-list')
    .getByTestId('receipt-card')
    .first();
  await expect(card).toBeVisible();
  await expect(card.locator('.list-row-primary')).toContainText('−¥5,000');
  // 金額は税引後の1つだけ(国内株式・投資信託の税引前の小行は出さない)
  await expect(card.locator('.receipt-before-tax-sub')).toHaveCount(0);
  // 主役だけがマイナス表示(赤の目印付き)になる
  await expect(
    card.locator('.list-row-primary [data-negative="true"]'),
  ).toHaveCount(1);
  // 補助の売却額は行に出さない
  await expect(card.locator('.list-row-secondary')).toHaveCount(0);
  // 詳細ダイアログには税引前・税額・税引後を出す
  await card.getByTestId('receipt-row-button').click();
  const dialog = page.getByTestId('receipt-detail-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('税引前');
  await expect(dialog).toContainText('税額');
  await expect(dialog).toContainText('税引後');
  await expect(dialog).toContainText('売却額');
  await expect(dialog).toContainText('¥55,000');
  await dialog.getByTestId('detail-dialog-close').click();
});

test('行の日付は月/日で出す', async ({ page }) => {
  await mockApi(page);
  await page.goto('/receipts');

  const card = page.getByTestId('receipt-card-list').getByTestId('receipt-card').first();
  await expect(card).toBeVisible();
  await expect(card.locator('.list-row-meta')).toContainText('3/1');
});

test('国内株式は分割約定をまとめた件数を月に出し、小計には全約定を含める', async ({ page }) => {
  await mockApi(page);
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(paginated([
        DOMESTIC,
        { ...DOMESTIC, id: 'second', trade_date: '2024-02-02', taxes: 1016, realized_profit_and_loss_after_tax: 3984 },
        { ...DOMESTIC, id: 'third', trade_date: '2024-02-02', taxes: 1016, realized_profit_and_loss_after_tax: 3984 },
      ])),
    }),
  );
  await page.goto('/receipts');
  await page.getByRole('tab', { name: /国内株式/ }).click();
  const list = page.getByTestId('receipt-card-list');
  const cards = list.getByTestId('receipt-card');
  await expect(cards).toHaveCount(2);
  await expect(cards.first()).toContainText('7,968');
  await cards.first().getByRole('button').click();
  const dialog = page.getByTestId('receipt-detail-dialog');
  await expect(dialog.locator('tbody tr')).toHaveCount(2);
  await expect(dialog.locator('tbody tr').first()).toContainText('3,984');
  await dialog.getByTestId('detail-dialog-close').click();

  const groups = list.getByTestId('receipt-card-group');
  await expect(groups).toHaveCount(1);
  await expect(groups.first()).toContainText('2024年2月');
  await expect(groups.first()).toContainText('2件');
  await expect(groups.first()).not.toContainText('2024年2月1日');
  await expect(groups.first()).not.toContainText('2024年2月2日');

  await page.setViewportSize({ width: 1280, height: 900 });
  const table = page.getByRole('table');
  const monthHeading = table.locator('tbody tr').filter({ hasText: '2024年2月' });
  await expect(monthHeading.first()).toBeVisible();
  const amounts = await monthHeading.first().locator('td:not([colspan])').allTextContents();
  const monthlyTax = 3_047;
  expect(amounts.map((text) => Number(text.replace(/[¥,]/g, '').replace('−', '-')))).toEqual([
    15_000, -monthlyTax, 15_000 - monthlyTax,
  ]);
});

test('長い口座名は詳細ダイアログで折り返して全文を出す', async ({ page }) => {
  const longAccount =
    'SBI証券 東京本店第一営業部 特定口座(新NISA成長投資枠・つみたて投資枠・iDeCo・ジュニアNISA兼用) 管理番号1234567890';
  await mockApi(page);
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(
        paginated([{ ...DOMESTIC, account: longAccount }]),
      ),
    }),
  );
  await page.goto('/receipts');
  await page.getByRole('tab', { name: '国内株式' }).click();

  const row = page.getByTestId('receipt-row-button').first();
  await expect(row).not.toContainText(longAccount);
  await row.click();
  const account = page.getByTestId('receipt-detail-dialog').getByText(longAccount);
  await expect(account).toBeVisible();
  const metrics = await account.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    return {
      clipped: el.scrollHeight > el.clientHeight + 1,
      lines: new Set(
        [...range.getClientRects()].map((rect) => Math.round(rect.top)),
      ).size,
    };
  });
  expect(metrics.clipped, '口座名は省略しない').toBe(false);
  expect(metrics.lines, '口座名は折り返して全文を出す').toBeGreaterThanOrEqual(2);
});
