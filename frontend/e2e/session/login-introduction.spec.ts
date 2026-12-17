import type { Page } from '@playwright/test';
import { expect, json, mockSession, paginated, test } from '../support/test';

async function mockAnonymous(page: Page) {
  await page.route(/\/api\/v1\/session$/, (route) => route.fulfill(json({}, 401)));
}

test('未ログインのホームに紹介と2つのログイン操作が表示される', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/');

  await expect(page.getByRole('heading', { name: '資産と損益を、ひと目で。' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'ホーム', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'ログイン', exact: true })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: '保有資産を一覧で' })).toBeVisible();
  await expect(page.getByRole('heading', { name: '取引明細を月ごとに' })).toBeVisible();
  await expect(page.getByRole('heading', { name: '配当と評価損益を追う' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Googleでログイン' })).toHaveCount(2);
});

for (const [width, variant, theme, colorScheme] of [
  [1280, 'desktop', 'system', 'dark'],
  [390, 'mobile', 'system', 'dark'],
  [1280, 'desktop', 'dark', 'light'],
  [390, 'mobile', 'dark', 'light'],
  [1280, 'desktop', 'light', 'dark'],
  [390, 'mobile', 'light', 'dark'],
] as const) {
  test(`紹介画像がアプリのテーマに従う (${variant}, ${theme}, OS ${colorScheme})`, async ({ page }) => {
    await page.setViewportSize({ width, height: width === 1280 ? 800 : 844 });
    await page.emulateMedia({ colorScheme });
    await page.addInitScript((theme) => localStorage.setItem('setting_theme', theme), theme);
    await mockAnonymous(page);
    await page.goto('/');

    const images = page.locator('.home-introduction picture img');
    const names = [`home-${variant}`, 'holdings', 'transactions', `dividends-${variant}`];
    const resolvedTheme = theme === 'system' ? colorScheme : theme;
    const suffix = resolvedTheme === 'dark' ? '-dark' : '';
    await expect(page.locator('html')).toHaveAttribute('data-theme', resolvedTheme);
    await expect(images).toHaveCount(names.length);
    for (const [index, name] of names.entries()) {
      const image = images.nth(index);
      await image.scrollIntoViewIfNeeded();
      await expect.poll(() => image.evaluate((element: HTMLImageElement) =>
        element.naturalWidth > 0 ? new URL(element.currentSrc).pathname : '',
      )).toBe(`/images/login/${name}${suffix}.png`);
    }
  });
}

test('ホームのGoogleログイン操作でOAuth認証を開始する', async ({ page }) => {
  await mockAnonymous(page);
  await page.route(/\/api\/v1\/oauth\/google\/authorize$/, (route) =>
    route.fulfill({ status: 200, contentType: 'text/plain', body: '' }),
  );

  await page.goto('/');

  const authorization = page.waitForRequest(/\/api\/v1\/oauth\/google\/authorize$/);
  await page.getByRole('button', { name: 'Googleでログイン' }).first().click();
  await expect(await authorization).toBeTruthy();
});

test('ログイン済みのホームでは従来のダッシュボードを表示する', async ({ page }) => {
  await page.route(/\/api\/v1\//, (route) => route.fulfill(json(paginated([]))));
  await mockSession(page);

  await page.goto('/');

  await expect(page.getByTestId('home-overview')).toBeVisible();
  await expect(page.getByRole('heading', { name: '資産と損益を、ひと目で。' })).toHaveCount(0);
});

test('/loginで共通のログイン案内が表示され、Google認証へ進める', async ({ page }) => {
  await mockAnonymous(page);
  await page.route(/\/api\/v1\/oauth\/google\/authorize$/, (route) =>
    route.fulfill({ status: 200, contentType: 'text/plain', body: '' }),
  );

  await page.goto('/login');

  const login = page.getByTestId('login-prompt');
  await expect(login).toBeVisible();
  await expect(login.getByRole('button', { name: 'Googleでログイン' })).toBeVisible();
  const authorization = page.waitForRequest(/\/api\/v1\/oauth\/google\/authorize$/);
  await login.getByRole('button', { name: 'Googleでログイン' }).click();
  await expect(await authorization).toBeTruthy();
});

test('保護ページからログインへ進むと共通のログイン案内が表示される', async ({ page }) => {
  await mockAnonymous(page);

  await page.goto('/assetbalance');

  await expect(page).toHaveURL(/\/login$/);
  await expect(page.getByTestId('login-prompt')).toBeVisible();
});
