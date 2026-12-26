import AxeBuilder from '@axe-core/playwright';
import { expect, json, mockSession, test } from '../support/test';
import { mockCsvKindStats, openCsvDelete, savedCount } from '../support/csv-page';

test.use({ viewport: { width: 390, height: 844 } });

for (const standard of [16, 32]) {
  for (const target of ['アカウント', 'CSV']) {
    test(`${target}削除の説明と各ボタンをキーで往復できる（標準フォント${standard}px）`, async ({ page }) => {
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Page.setFontSizes', { fontSizes: { standard } });
      await mockSession(page);
      if (target === 'CSV') {
        await mockCsvKindStats(page, { counts: () => ({ dividend: 350 }) });
        await page.goto('/csv');
        await expect(savedCount(page, 'dividend')).toContainText('350件');
        await openCsvDelete(page, 'dividend');
      } else {
        await page.goto('/settings');
        await page.getByRole('button', { name: 'アカウントを削除' }).click();
      }

      const dialog = page.getByRole('dialog');
      const cancel = dialog.getByRole('button', { name: 'キャンセル' });
      const confirm = dialog.getByRole('button', { name: '削除する' });
      const close = dialog.getByRole('button', { name: '閉じる' });
      const description = dialog.locator('#confirm-delete-desc');
      await expect(confirm).toBeEnabled();
      await expect(cancel).toBeFocused();

      const scrollable = await description.evaluate(el => el.scrollHeight > el.clientHeight);
      const stops = scrollable ? [confirm, close, description] : [confirm, close];
      for (const stop of stops) {
        await page.keyboard.press('Tab');
        await expect(stop).toBeFocused();
      }
      if (scrollable) await page.keyboard.press('End');
      await expect.poll(() => description.evaluate(el =>
        el.scrollHeight - el.clientHeight - el.scrollTop,
      )).toBeLessThanOrEqual(1);
      await page.keyboard.press('Tab');
      await expect(cancel).toBeFocused();
      for (const stop of [...stops.reverse(), cancel]) {
        await page.keyboard.press('Shift+Tab');
        await expect(stop).toBeFocused();
      }

      const results = await new AxeBuilder({ page })
        .include('[role="dialog"]')
        .withRules(['scrollable-region-focusable'])
        .analyze();
      expect(results.violations).toEqual([]);

      if (target === 'CSV' && scrollable) {
        await page.route(/\/api\/v1\/dividends(?:\?.*)?$/, route =>
          route.fulfill(json({ error: { message: '削除に失敗しました' } }, 400)),
        );
        await page.keyboard.press('Tab');
        await page.keyboard.press('Enter');
        await expect(dialog.getByRole('alert')).toBeInViewport();
        await expect(cancel).toBeFocused();
        await page.keyboard.press('Enter');
        await expect(dialog).toBeHidden();
      }
    });
  }
}
