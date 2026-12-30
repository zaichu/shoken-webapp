import { checkAmountCell, expectCopied } from '../support/amount-copy';
import { expect, test, json, paginated, MOCK_USER, mockSession } from '../support/test';
import {
  domesticStocksFixture,
  domesticStocksWithName,
} from '../fixtures/receipts-print';

test.use({ viewport: { width: 1280, height: 900 } });

test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(60_000);
});

test('税引後はコピーだけ、選択はそのまま、余白は明細だけを開く', async ({ page }) => {
  await mockSession(page);
  const [row] = domesticStocksFixture(MOCK_USER.id);
  await page.route('**/api/v1/dividends*', route => route.fulfill(json(paginated([]))));
  await page.route('**/api/v1/domestic-stock-transactions*', route =>
    route.fulfill(json(paginated([{ ...row, purchase_price: 123.45 }]))));
  await page.goto('/receipts');
  await page.getByRole('tab', { name: '国内株式' }).click();
  const cells = page.getByRole('row').filter({ hasText: row.security_name }).getByRole('cell');
  await checkAmountCell(cells.last(), '-123456789');
  const dialog = page.getByRole('dialog');
  await expectCopied(dialog.getByRole('button', { name: /123\.45円をコピー/ }), '123.45');
  await expectCopied(dialog.getByRole('button', { name: /税.* 0円をコピー/ }), '0');
});

test('銘柄名のコピーでカーソルの右上に完了の札が出る', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-write', 'clipboard-read']);
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(domesticStocksFixture(MOCK_USER.id).slice(0, 2)))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
  await page.goto('/receipts');
  await page.getByRole('tab', { name: '国内株式' }).click();
  const table = page.getByRole('table');
  await expect(table).toBeVisible();
  const copyButton = table.getByRole('button', { name: /架空.*をコピー/ }).first();
  await expect(copyButton).toBeVisible();
  await copyButton.click();
  // 押した名前は残したまま、カーソルの右上に札が出る
  const popup = table.getByRole('status');
  await expect(popup).toContainText('コピーしました');
  // 札は押したボタンの右上に出る
  const buttonBox = await copyButton.boundingBox();
  const popupBox = await popup.boundingBox();
  expect(buttonBox).not.toBeNull();
  expect(popupBox).not.toBeNull();
  if (buttonBox && popupBox) {
    expect(
      Math.abs(popupBox.y + popupBox.height - buttonBox.y),
      '札の下端はボタンの上端',
    ).toBeLessThanOrEqual(2);
    expect(popupBox.x, '札はボタンの右側').toBeGreaterThanOrEqual(buttonBox.x);
  }
  // 連打しても古いタイマーが新しい表示を消さない
  await page.clock.fastForward(1_000);
  await page.evaluate(() => navigator.clipboard.writeText(''));
  await copyButton.click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe('架空フィナンシャル・グループ(9907)');
  await page.clock.fastForward(1_000);
  await expect(popup).toBeVisible();
  await page.clock.fastForward(1_000);
  await expect(popup).toHaveCount(0);
});

test('コピー直後に画面を移ってもエラーにならない', async ({
  page,
  context,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await context.grantPermissions(['clipboard-write', 'clipboard-read']);
  await mockSession(page);
  await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated(domesticStocksFixture(MOCK_USER.id).slice(0, 2)))),
  );
  await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
    route.fulfill(json(paginated([]))),
  );
  await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
    route.fulfill(json({ items: [] })),
  );
  await page.goto('/receipts');
  await page.getByRole('tab', { name: '国内株式' }).click();
  const table = page.getByRole('table');
  await expect(table).toBeVisible();
  await table.getByRole('button', { name: /架空.*をコピー/ }).first().click();
  // 札が出てタイマーが動いている状態でアプリ内遷移する
  await expect(table.getByRole('status')).toContainText('コピーしました');
  await page.getByRole('link', { name: 'ホーム' }).first().click();
  await expect(page).toHaveURL('/');
  await page.clock.fastForward(2_000);
  expect(errors).toEqual([]);
});

test.describe('スマホ', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('詳細ダイアログの銘柄名をコピーできる', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-write', 'clipboard-read']);
    await mockSession(page);
    await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated(domesticStocksFixture(MOCK_USER.id).slice(0, 2)))),
    );
    await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
      route.fulfill(json({ items: [] })),
    );
    await page.goto('/receipts');
    await page.getByRole('tab', { name: '国内株式' }).click();
    // 行全体が1つのボタンのため、行を押して詳細ダイアログを開く
    await page.getByTestId('receipt-row-button').first().click();
    const dialog = page.getByTestId('receipt-detail-dialog');
    await expect(dialog).toBeVisible();
    const copyButton = dialog.getByRole('heading').getByRole('button', { name: /をコピー/ });
    await copyButton.click();
    const popup = dialog.getByRole('status');
    await expect(popup).toContainText('コピーしました');
    await page.clock.fastForward(2_000);
    await expect(popup).toHaveCount(0);
    const clip = await page.evaluate(() => navigator.clipboard.readText());
    expect(clip).toBe('架空フィナンシャル・グループ(9907)');
    await expectCopied(dialog.getByRole('button', { name: /^税引後 / }), '-123456789');
    await page.clock.fastForward(2_000);
    await expect(popup).toHaveCount(0);
  });

  test('長い銘柄名でも完了の札が画面に収まる', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-write', 'clipboard-read']);
    await mockSession(page);
    const rows = domesticStocksWithName(
      MOCK_USER.id,
      '架空グローバル先端素材ソリューションホールディングス',
    );
    await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated(rows))),
    );
    await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
      route.fulfill(json({ items: [] })),
    );
    await page.goto('/receipts');
    await page.getByRole('tab', { name: '国内株式' }).click();
    await page.getByTestId('receipt-row-button').first().click();
    const dialog = page.getByTestId('receipt-detail-dialog');
    await expect(dialog).toBeVisible();
    await dialog.getByRole('heading').getByRole('button', { name: /をコピー/ }).click();
    const popup = dialog.getByRole('status');
    await expect(popup).toContainText('コピーしました');
    const box = await popup.boundingBox();
    expect(box).not.toBeNull();
    if (box) {
      expect(box.x, '札の左端は画面内').toBeGreaterThanOrEqual(0);
      expect(box.x + box.width, '札の右端は画面内').toBeLessThanOrEqual(390);
    }
  });

  test('短い銘柄名でも完了の札が画面に収まる', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-write', 'clipboard-read']);
    await mockSession(page);
    const rows = domesticStocksWithName(MOCK_USER.id, '架空電');
    await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated(rows))),
    );
    await page.route(/\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/, (route) =>
      route.fulfill(json(paginated([]))),
    );
    await page.route(/\/api\/v1\/dividend-per-share-estimates(?:\?.*)?$/, (route) =>
      route.fulfill(json({ items: [] })),
    );
    await page.goto('/receipts');
    await page.getByRole('tab', { name: '国内株式' }).click();
    await page.getByTestId('receipt-row-button').first().click();
    const dialog = page.getByTestId('receipt-detail-dialog');
    await expect(dialog).toBeVisible();
    await dialog.getByRole('heading').getByRole('button', { name: /をコピー/ }).click();
    const popup = dialog.getByRole('status');
    await expect(popup).toContainText('コピーしました');
    const box = await popup.boundingBox();
    expect(box).not.toBeNull();
    if (box) {
      expect(box.x, '札の左端は画面内').toBeGreaterThanOrEqual(0);
      expect(box.x + box.width, '札の右端は画面内').toBeLessThanOrEqual(390);
    }
  });
});
