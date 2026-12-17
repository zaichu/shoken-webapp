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
