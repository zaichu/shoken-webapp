import type { Locator, Page } from '@playwright/test';
import { expect, json } from './test';

/** 表の行を指す data-kind 値(API・拡張機能と同じ) */
export type CsvKindParam =
  | 'assetbalance'
  | 'fundbalance'
  | 'dividend'
  | 'domesticstock'
  | 'mutualfund';

const KIND_LABELS: Record<CsvKindParam, string> = {
  assetbalance: '資産管理(国内株式)',
  fundbalance: '資産管理(投資信託)',
  dividend: '取引明細(配当・分配金)',
  domesticstock: '取引明細(国内株式)',
  mutualfund: '取引明細(投資信託)',
};

/** CSV 管理ページの1行 */
export function csvRow(page: Page, kind: CsvKindParam): Locator {
  return page.locator(`tr[data-kind="${kind}"]`);
}

/** 行の「保存済み」件数 */
export function savedCount(page: Page, kind: CsvKindParam): Locator {
  return csvRow(page, kind).getByTestId('saved-count');
}

/** 行の状態文 */
export function rowStatus(page: Page, kind: CsvKindParam): Locator {
  return csvRow(page, kind).locator('span[data-status]');
}

export function csvChoice(page: Page, kind: CsvKindParam): Locator {
  return page.getByRole('group').getByRole('button', { name: KIND_LABELS[kind] });
}

export async function chooseCsvFile(page: Page, kind: CsvKindParam) {
  await page.getByRole('button', { name: 'CSVファイルから取り込み' }).click();
  const chooser = page.waitForEvent('filechooser');
  await csvChoice(page, kind).click();
  return chooser;
}

export async function importCsvFile(
  page: Page,
  kind: CsvKindParam,
  filePath: string,
): Promise<void> {
  const chooser = await chooseCsvFile(page, kind);
  await chooser.setFiles(filePath);
}

export async function openCsvDelete(page: Page, kind: CsvKindParam): Promise<void> {
  await page.getByRole('button', { name: '種類を選んで削除' }).click();
  await csvChoice(page, kind).click();
  await expect(page.getByRole('dialog')).toBeVisible();
}

interface StatsOptions {
  /** 保存済み件数。呼ばれるたびに読むので、テスト中の DB 更新をそのまま反映できる */
  counts: () => Partial<Record<CsvKindParam, number>>;
  /** 最終取込日時(ISO8601, UTC)。状態の表示を固定したいときだけ指定する */
  latest?: () => Partial<Record<CsvKindParam, string>>;
}

/** 種類ごとの件数・最終取込日時を返す API をモックする */
export async function mockCsvKindStats(page: Page, options: StatsOptions): Promise<void> {
  await page.route(/\/api\/v1\/csv-kinds\/stats$/, (route) => {
    const counts = options.counts();
    const latest = options.latest?.() ?? {};
    return route.fulfill(
      json({
        kinds: (Object.keys(KIND_LABELS) as CsvKindParam[]).map((kind) => ({
          kind,
          label: KIND_LABELS[kind],
          count: counts[kind] ?? 0,
          ...(latest[kind] ? { latest_imported_at: latest[kind] } : {}),
        })),
      }),
    );
  });
}
