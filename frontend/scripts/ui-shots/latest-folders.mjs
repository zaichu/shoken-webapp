#!/usr/bin/env node
// 撮った画像を latest/ の画面ごとのフォルダへ並べ、開くだけで画像が見える README を置く。
// フォルダは画面名を「・」で区切ったもの(例: 資産管理/国内株式/PC-ライト.png)。
//
// 使い:
//   node scripts/ui-shots/latest-folders.mjs --from <撮影先> --dir <latest のディレクトリ> --commit <main の SHA> --date <ISO日時>

import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { SCREENS, THEMES, VIEWPORTS, shouldScroll, shouldShoot } from './screens.mjs';

const SIZE_NAMES = { 390: 'スマホ', 1280: 'PC', 1920: '大画面' };
const THEME_NAMES = { light: 'ライト', dark: 'ダーク' };

const { values: options } = parseArgs({
  options: {
    from: { type: 'string' },
    dir: { type: 'string' },
    commit: { type: 'string' },
    date: { type: 'string' },
  },
});
if (!options.from || !options.dir || !options.commit || !options.date) {
  throw new Error('--from --dir --commit --date は必須です');
}

const url = (path) => encodeURI(path).replaceAll('(', '%28').replaceAll(')', '%29');
const image = (name) => `<a href="${url(name)}"><img src="${url(name)}" width="400"></a>`;

function placeScreen(screen) {
  const folder = screen.label.split('・').join('/');
  mkdirSync(join(options.dir, folder), { recursive: true });
  const sections = [];
  for (const [width, size] of Object.entries(SIZE_NAMES)) {
    const viewport = VIEWPORTS.find((item) => item.width === Number(width));
    if (!shouldShoot(screen, viewport)) {
      continue;
    }
    const states = shouldScroll(screen, viewport) ? [['', ''], ['-scrolled', '-スクロール後']] : [['', '']];
    for (const [suffix, state] of states) {
      const cells = THEMES.map((theme) => {
        const name = `${size}-${THEME_NAMES[theme]}${state}.png`;
        copyFileSync(
          join(options.from, `${screen.key}-${viewport.width}x${viewport.height}-${theme}${suffix}.png`),
          join(options.dir, folder, name),
        );
        return image(name);
      });
      sections.push(`## ${size}${state.replace('-', '・')}`, '', cells.join(' '), '');
    }
  }
  writeFileSync(join(options.dir, folder, 'README.md'), [`# ${screen.label}`, '', ...sections].join('\n'));
  return `- [${screen.label}](${url(folder)})`;
}

const lines = ['# 最新の画面', '', ...SCREENS.map(placeScreen), '', `撮影: ${options.date} / main ${options.commit}`, ''];
writeFileSync(join(options.dir, 'README.md'), lines.join('\n'));
console.log(`画面ごとのフォルダに並べました: ${options.dir}`);
