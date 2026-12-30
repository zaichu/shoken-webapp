import type { Page } from '@playwright/test';
import { expect } from './test';

export async function applyJuneWithoutYear(page: Page) {
  const entry = page.getByRole('button', { name: /^(条件・並べ替え$|期間 )/, expanded: false });
  await entry.click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '年月' }).click();
  const year = dialog.getByRole('combobox', { name: '年', exact: true });
  const month = dialog.getByRole('combobox', { name: '月', exact: true });
  await year.selectOption('2025');
  await month.selectOption('06');
  await year.selectOption('');
  await dialog.getByRole('button', { name: /この期間で絞る|この条件で表示/ }).click();
  await expect(page.getByRole('button', { name: /期間 2026年6月/ })).toBeVisible();

  await entry.click();
  await expect(year).toHaveValue('2026');
  await expect(month).toHaveValue('06');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
}
