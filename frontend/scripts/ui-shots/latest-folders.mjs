#!/usr/bin/env node
// 撮った画像を latest/ の画面ごとのフォルダへ並べ、開くだけで画像が見える README を置く。
// フォルダは画面名を「・」で区切ったもの(例: 資産管理/国内株式/PC-ライト.png)。
//
// 使い:
//   node scripts/ui-shots/latest-folders.mjs --from <撮影先> --dir <latest のディレクトリ> --commit <main の SHA> --date <ISO日時>

import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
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

const url = (path) => path.split('/').map(encodeURIComponent).join('/');
const image = (path, width) => `<a href="${url(path)}"><img src="${url(path)}" width="${width}"></a>`;

function placeScreen(screen) {
  const folder = screen.label.split('・').join('/');
  const placed = new Set();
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
        mkdirSync(join(options.dir, folder), { recursive: true });
        copyFileSync(source, join(options.dir, folder, name));
        placed.add(name);
        cells.push(image(name, 400));
      }
      if (cells.length) {
        sections.push(`## ${size}${state.replace('-', '・')}`, '', cells.join(' '), '');
      }
    }
  }
  if (placed.size) {
    writeFileSync(join(options.dir, folder, 'README.md'), [`# ${screen.label}`, '', ...sections].join('\n'));
  }
  return { folder, placed };
}

rmSync(options.dir, { recursive: true, force: true });
mkdirSync(options.dir, { recursive: true });

const lines = [
  '# 最新の画面',
  '',
  '画面名を押すと、その画面のすべての画像が見られます。データはすべて架空です。',
  '',
];
let group = '';
for (const screen of SCREENS) {
  const { folder, placed } = placeScreen(screen);
  if (!placed.size) {
    continue;
  }
  const name = screen.label.split('・')[0];
  if (name !== group) {
    group = name;
    lines.push(`## ${group}`, '');
  }
  lines.push(`### <a href="${url(folder)}">${screen.label}</a>`, '');
  const thumbnails = [['スマホ-ライト.png', 160], ['PC-ライト.png', 480]].filter(([file]) => placed.has(file));
  lines.push(thumbnails.map(([file, width]) => image(`${folder}/${file}`, width)).join(' '), '');
}
lines.push(`撮影: ${options.date} / main ${options.commit}`, '');
writeFileSync(join(options.dir, 'README.md'), lines.join('\n'));
console.log(`画面ごとのフォルダに並べました: ${options.dir}`);
