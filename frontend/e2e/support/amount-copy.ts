import type { Locator } from '@playwright/test';
import { expect } from './test';

export async function expectCopied(button: Locator, expected: string) {
  const page = button.page();
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.evaluate(() => navigator.clipboard.writeText(''));
  await button.click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(expected);
  await expect(button.getByRole('status')).toBeVisible();
}

export async function checkAmountCell(cell: Locator, expected: string) {
  const page = cell.page();
  const dialog = page.getByRole('dialog');
  const button = cell.getByRole('button', { name: /円をコピー/ }).first();
  await expectCopied(button, expected);
  await expect(dialog).toHaveCount(0);
  await page.evaluate(() => navigator.clipboard.writeText('保持'));
  const box = (await button.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 2, y, { steps: 8 });
  await page.mouse.up();
  expect(await page.evaluate(() => window.getSelection()?.toString())).toBeTruthy();
  await expect(dialog).toHaveCount(0);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('保持');
  await cell.click({ position: { x: 2, y: 2 } });
  await expect(dialog).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('保持');
}
