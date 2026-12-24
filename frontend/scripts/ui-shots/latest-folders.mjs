#!/usr/bin/env node
// 撮った画像を latest/ の画面ごとのフォルダへ並べ、開くだけで画像が見える README を置く。
// フォルダは画面名を「・」で区切ったもの(例: 資産管理/国内株式/PC-ライト.png)。
//
// 使い:
//   node scripts/ui-shots/latest-folders.mjs --from <撮影先> --dir <latest のディレクトリ> --commit <main の SHA> --date <ISO日時>

import { copyFileSync, existsSync, mkdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { SCREENS, THEMES, VIEWPORTS } from './screens.mjs';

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
  const sections = [];
  for (const [width, size] of Object.entries(SIZE_NAMES)) {
    const viewport = VIEWPORTS.find((item) => item.width === Number(width));
    for (const [suffix, state] of [['', ''], ['-scrolled', '-スクロール後']]) {
      const cells = [];
      for (const theme of THEMES) {
        const source = join(options.from, `${screen.key}-${viewport.width}x${viewport.height}-${theme}${suffix}.png`);
        if (!existsSync(source)) {
          continue;
        }
        const name = `${size}-${THEME_NAMES[theme]}${state}.png`;
        mkdirSync(join(staged, folder), { recursive: true });
        copyFileSync(source, join(staged, folder, name));
        cells.push(image(name));
      }
      if (cells.length) {
        sections.push(`## ${size}${state.replace('-', '・')}`, '', cells.join(' '), '');
      }
    }
  }
  if (!sections.length) {
    return null;
  }
  writeFileSync(join(staged, folder, 'README.md'), [`# ${screen.label}`, '', ...sections].join('\n'));
  return folder;
}

const staged = `${options.dir}.new`;
rmSync(staged, { recursive: true, force: true });

const lines = ['# 最新の画面', ''];
for (const screen of SCREENS) {
  const folder = placeScreen(screen);
  if (folder) {
    lines.push(`- [${screen.label}](${url(folder)})`);
  }
}
if (lines.length === 2) {
  throw new Error(`並べる画像がないため、今の画像を残して止めました: ${options.from}`);
}
lines.push('', `撮影: ${options.date} / main ${options.commit}`, '');
writeFileSync(join(staged, 'README.md'), lines.join('\n'));
rmSync(options.dir, { recursive: true, force: true });
renameSync(staged, options.dir);
console.log(`画面ごとのフォルダに並べました: ${options.dir}`);
