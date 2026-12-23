#!/usr/bin/env node
// latest/ の README.md を作る。画面名・何が写っているかの一覧と、撮った main の
// コミット・日時を書く(Muse に見せて横断レビューをもらうための目録)。
//
// 使い:
//   node scripts/ui-shots/latest-readme.mjs --dir <latest のディレクトリ> --commit <main の SHA> --date <ISO日時>

import { readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { SCREENS } from './screens.mjs';

function parseArgs(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--dir') {
      options.dir = argv[(index += 1)];
    } else if (arg === '--commit') {
      options.commit = argv[(index += 1)];
    } else if (arg === '--date') {
      options.date = argv[(index += 1)];
    } else {
      throw new Error(`不明な引数: ${arg}`);
    }
  }
  if (!options.dir || !options.commit || !options.date) {
    throw new Error('--dir --commit --date は必須です');
  }
  return options;
}

const options = parseArgs(process.argv.slice(2));

const files = readdirSync(options.dir).filter((file) => file.endsWith('.png')).sort();
const lines = [
  '# 最新の全画面スクリーンショット',
  '',
  `撮った main のコミット: ${options.commit}`,
  `撮った日時(UTC): ${options.date}`,
  '',
  'データはすべて架空のモック。`-scrolled` はスクロール後の画像。',
  '',
  '| 画面キー | 画面名 | パス | 撮影画像 |',
  '| --- | --- | --- | --- |',
];
for (const screen of SCREENS) {
  const links = files
    .filter((file) => file.split(/-\d+x\d+-/)[0] === screen.key)
    .map((file) => `[${file.slice(screen.key.length + 1, -4)}](${file})`);
  if (links.length) {
    lines.push(`| ${screen.key} | ${screen.label} | ${screen.path} | ${links.join(' ')} |`);
  }
}
lines.push('');

writeFileSync(join(options.dir, 'README.md'), `${lines.join('\n')}`);
console.log(`README.md を書きました: ${options.dir}`);
