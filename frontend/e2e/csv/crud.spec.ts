import type { Request } from '@playwright/test';
import { readFileSync } from 'node:fs';
import * as path from 'node:path';
import { expect, json, mockSession, test } from '../support/test';
import {
  csvRow,
  importCsvFile,
  mockCsvKindStats,
  openCsvDelete,
  rowStatus,
  savedCount,
} from '../support/csv-page';

function fixtureDir(): string {
  return path.resolve(test.info().project.testDir, 'fixtures/csv');
}

async function expectCsv(request: Request, filePath: string) {
  expect(request.method()).toBe('POST');
  const form = await new Response(request.postDataBuffer(), {
    headers: { 'Content-Type': request.headers()['content-type'] },
  }).formData();
  const file = form.get('file');
  if (!(file instanceof File)) throw new Error('file に CSV がありません');
  expect(file.name).toBe(path.basename(filePath));
  expect(Buffer.from(await file.arrayBuffer())).toEqual(readFileSync(filePath));
}

const SCENARIOS = [
  {
    row: 'dividend', label: '配当・分配金', api: 'dividend',
    listPath: /\/api\/v1\/dividends(?:\?.*)?$/,
    base: 3, inserted: 5, skipped: 0, total: 8,
  },
  {
    row: 'domesticstock', label: '国内株式', api: 'domestic-stock',
    listPath: /\/api\/v1\/domestic-stock-transactions(?:\?.*)?$/,
    base: 3, inserted: 10, skipped: 1, total: 13,
  },
  {
    row: 'mutualfund', label: '投資信託', api: 'mutual-fund',
    listPath: /\/api\/v1\/mutual-fund-transactions(?:\?.*)?$/,
    base: 2, inserted: 3, skipped: 0, total: 5,
  },
] as const;

test.describe('取引明細 CSV 取込・削除', () => {
  test.beforeEach(async ({ page }) => {
    await mockSession(page);
  });

  for (const scenario of SCENARIOS) {
    const { row, label, api, total } = scenario;
    test(`${label} - base取込→追加取込(反映・スキップ)→全件削除`, async ({ page }) => {
      let saved = 0;
      let deletes = 0;
      await mockCsvKindStats(page, { counts: () => ({ [row]: saved }) });
      await page.route(scenario.listPath, route => {
        expect(route.request().method()).toBe('DELETE');
        deletes += 1;
        saved = 0;
        return route.fulfill(json({}));
      });

      await page.goto('/assetbalance');
      await page.getByRole('link', { name: 'CSV管理' }).click();
      await expect(page).toHaveURL('/csv');
      await expect(csvRow(page, row).getByTestId('csv-file-input')).toBeAttached();
      const count = savedCount(page, row);
      await expect(count).toContainText('0件');

      for (const { suffix, inserted, skipped, expected } of [
        { suffix: 'base', inserted: scenario.base, skipped: 0, expected: scenario.base },
        { suffix: 'additional', inserted: scenario.inserted, skipped: scenario.skipped, expected: total },
      ]) {
        const file = path.join(fixtureDir(), `${row}-${suffix}.csv`);
        const rows = inserted + skipped;
        let validated = false;
        await page.route(`**/api/v1/${api}-import-validations`, async route => {
          await expectCsv(route.request(), file);
          validated = true;
          await route.fulfill(json({ total_rows: rows, valid_rows: rows, errors: [], rows: [] }));
        }, { times: 1 });
        await page.route(`**/api/v1/${api}-imports`, async route => {
          await expectCsv(route.request(), file);
          expect(validated).toBe(true);
          saved += inserted;
          await route.fulfill(json({ inserted, skipped, errors: [] }));
        }, { times: 1 });
        await importCsvFile(page, row, file);
        await expect(count).toContainText(`${expected}件`);
      }

      await openCsvDelete(page, row);
      const modal = page.getByRole('dialog');
      await expect(modal).toContainText(label);
      await expect(modal).toContainText('元に戻せません');
      await expect(modal).toContainText(`${total}件`);

      const cancelButton = modal.getByRole('button', { name: 'キャンセル' });
      await expect(cancelButton).toBeFocused();
      await cancelButton.click();
      await expect(modal).toBeHidden();
      expect(deletes).toBe(0);

      await openCsvDelete(page, row);
      await modal.getByRole('button', { name: /削除/ }).click();
      await expect(modal).toBeHidden();
      await expect(count).toContainText('0件');
      expect(deletes).toBe(1);
    });
  }

  test('削除中は背景に移動せず、失敗したらモーダルにエラーを残して再試行できる', async ({ page }) => {
    let savedRows = 350;
    let deleteCount = 0;
    const firstDelete = Promise.withResolvers<void>();
    await mockCsvKindStats(page, { counts: () => ({ dividend: savedRows }) });
    await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, async route => {
      expect(route.request().method()).toBe('DELETE');
      deleteCount += 1;
      if (deleteCount === 1) {
        await firstDelete.promise;
        return route.fulfill(json({ error: { message: '削除に失敗しました' } }, 400));
      }
      savedRows = 0;
      return route.fulfill(json({}));
    });

    await page.goto('/csv');
    const count = savedCount(page, 'dividend');
    await expect(count).toContainText('350件', { timeout: 10000 });

    await openCsvDelete(page, 'dividend');
    const modal = page.getByRole('dialog');
    await expect(modal).toBeVisible();
    // 開いた時点で件数を取り直すため、確定は件数が確定してから押せる
    const confirmButton = modal.getByRole('button', { name: /削除/ });
    await expect(confirmButton).toBeEnabled();
    await page.keyboard.press('Tab');
    await expect(confirmButton).toBeFocused();
    await page.keyboard.press('Enter');
    try {
      await expect.poll(() => deleteCount).toBe(1);
      await expect(modal.getByRole('button', { disabled: false })).toHaveCount(0);
      for (const key of ['Tab', 'Tab', 'Tab', 'Enter', 'Shift+Tab', 'Shift+Tab', 'Enter', 'Escape']) {
        await page.keyboard.press(key);
        expect(await modal.evaluate(el => el.matches(':focus-within'))).toBe(true);
      }
      await page.mouse.click(10, 10);
      await page.keyboard.press('Shift+Tab');
      expect(await modal.evaluate(el => el.matches(':focus-within'))).toBe(true);
      await expect(modal).toBeVisible();
      await expect(page).toHaveURL('/csv');
      expect(deleteCount).toBe(1);
    } finally {
      firstDelete.resolve();
    }

    // 失敗: モーダルは開いたまま理由を出す
    await expect(modal.getByRole('alert')).toContainText('削除に失敗しました', {
      timeout: 10000,
    });
    expect(deleteCount).toBe(1);

    // 同じモーダルから再試行できる
    await expect(confirmButton).toBeEnabled();
    await expect(modal.getByRole('button', { name: 'キャンセル' })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(confirmButton).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(modal).toBeHidden();
    expect(deleteCount).toBe(2);
    await expect(count).toContainText('0件');
    await expect(csvRow(page, 'dividend').getByRole('button', { name: 'メニュー' })).toBeFocused();
  });

  test('削除確認を閉じても削除しても、操作した行のメニューにフォーカスが戻る', async ({ page }) => {
    let count = 3;
    await mockCsvKindStats(page, { counts: () => ({ dividend: count }) });
    await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, (route) => {
      expect(route.request().method()).toBe('DELETE');
      count = 0;
      return route.fulfill(json({}));
    });
    await page.goto('/csv');
    const menu = csvRow(page, 'dividend').getByRole('button', { name: 'メニュー' });

    await openCsvDelete(page, 'dividend');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(menu).toBeFocused();

    await openCsvDelete(page, 'dividend');
    await page.getByRole('dialog').getByRole('button', { name: /削除/ }).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(savedCount(page, 'dividend')).toContainText('0');
    await expect(menu).toBeFocused();
  });

  const dividendCsv = path.resolve('../backend/tests/fixtures/rakuten/dividendlist.csv');

  for (const result of ['成功', '一部失敗', '通信失敗', '分割中断'] as const) {
    test(`送信後のキャンセルで保存結果を反映する（${result}）`, async ({ page }) => {
      let count = 30;
      let imports = 0;
      let validated = 0;
      await mockCsvKindStats(page, { counts: () => ({ dividend: count }) });
      await page.route('**/api/v1/dividend-import-validations', route => {
        const size = result === '分割中断' && !validated ? 500 : 4;
        const rows = Array.from({ length: size }, () => ({ id: ++validated }));
        return route.fulfill(json({ total_rows: size, valid_rows: size, errors: [], rows }));
      });
      const { promise, resolve } = Promise.withResolvers<void>();
      await page.route('**/api/v1/dividend-imports', async route => {
        imports++;
        await promise;
        if (result === '通信失敗') return route.abort();
        const errors = result === '一部失敗' ? [{ row: 2, message: '保存対象外' }] : [];
        const inserted = result === '分割中断' ? 500 : 4 - errors.length;
        count += inserted;
        return route.fulfill(json({ inserted, skipped: 0, errors }));
      });
      await page.goto('/csv');
      const sent = page.waitForRequest('**/api/v1/dividend-imports');
      if (result === '分割中断') {
        const csv = new TextDecoder('shift_jis').decode(readFileSync(dividendCsv));
        const [title, header, ...rows] = csv.trim().split(/\r?\n/);
        const data = Array.from({ length: 504 }, (_, i) => rows[i % rows.length]);
        await csvRow(page, 'dividend').getByTestId('csv-file-input').setInputFiles({
          name: 'dividendlist.csv', mimeType: 'text/csv',
          buffer: Buffer.from([title, header, ...data].join('\n')),
        });
      } else {
        await importCsvFile(page, 'dividend', dividendCsv);
      }
      await sent;
      const fetch = page.getByTestId('csv-fetch-button');
      await fetch.click();
      await expect(fetch).toBeDisabled();
      const status = rowStatus(page, 'dividend');
      expect.soft(await status.innerText()).toContain('確認');
      expect.soft(await page.getByTestId('csv-sync-cancelled').count()).toBe(0);
      resolve();
      await expect(fetch).toBeEnabled();
      await expect(savedCount(page, 'dividend')).toContainText(String(count));
      expect(imports).toBe(1);
      if (result !== '通信失敗') {
        expect(await status.innerText()).toContain(String(count - 30));
      }
      if (result === '分割中断') expect(await status.innerText()).toContain('中止');
      if (result === '一部失敗' || result === '通信失敗') {
        await expect(status).toHaveAttribute('data-status', 'failed');
        await csvRow(page, 'dividend').getByTestId('status-detail').click();
        const detail = csvRow(page, 'dividend').getByTestId('status-detail-content');
        await expect(detail).toContainText(result === '一部失敗' ? '保存対象外' : 'ネットワーク');
      }
    });
  }

  test('取込が400で失敗したときはサーバーの理由をそのまま表示する', async ({ page }) => {
    await mockCsvKindStats(page, { counts: () => ({ dividend: 0 }) });
    await page.route('**/api/v1/dividend-import-validations', route =>
      route.fulfill(json({ total_rows: 4, valid_rows: 4, errors: [], rows: [] })),
    );
    await page.route('**/api/v1/dividend-imports', (route) =>
      route.fulfill({
        status: 400,
        contentType: 'application/json',
        body: JSON.stringify({
          error: {
            code: 'CSV_ERROR',
            message: 'CSVファイル（.csv）のみアップロードできます',
          },
        }),
      }),
    );
    await page.goto('/csv');
    await importCsvFile(page, 'dividend', dividendCsv);

    const status = rowStatus(page, 'dividend');
    await expect(status).toHaveAttribute('data-status', 'failed');
    expect(await status.innerText()).not.toContain('楽天証券');
    expect(await status.innerText()).toMatch(/もう一度.*取り込/);
    const detailButton = csvRow(page, 'dividend').getByTestId('status-detail');
    const detail = csvRow(page, 'dividend').getByTestId('status-detail-content');
    await detailButton.click();
    await expect(detail).toContainText('CSVファイル（.csv）のみアップロードできます');
  });
});
