import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import * as screens from './ui-shots/screens.mjs';

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'ui-shots-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test('latest の公開時だけ画面・幅の指定を拒否する', (t) => {
  const dir = fixture(t);
  // 引数の検査を通過したら最初の git 呼び出しで止め、ビルドや公開は行わない
  writeFileSync(join(dir, 'git'), '#!/bin/sh\nexit 42\n', { mode: 0o755 });
  const run = (...args) => spawnSync('bash', ['ui-shots.sh', 'test', ...args], {
    cwd: import.meta.dirname,
    env: { ...process.env, PATH: `${dir}:${process.env.PATH}` },
  }).status;

  assert.equal(run('latest'), 42);
  for (const filter of [['--only', 'home'], ['--viewports', '390'], ['--only', '']]) {
    assert.equal(run('latest', ...filter), 2);
    assert.equal(run('latest', ...filter, '--no-push'), 42);
    assert.equal(run('after', '--pr', '1', ...filter), 42);
  }
});

test('最新画像を画面ごとのフォルダへ並べ、1枚でも欠けていれば失敗する', (t) => {
  const from = fixture(t);
  const dir = join(fixture(t), 'latest');
  const run = () => spawnSync(process.execPath, [
    'ui-shots/latest-folders.mjs', '--from', from, '--dir', dir, '--commit', 'abc', '--date', '2026-01-01',
  ], { cwd: import.meta.dirname }).status;
  for (const screen of screens.SCREENS) {
    for (const viewport of screens.VIEWPORTS.filter((item) => screens.shouldShoot(screen, item))) {
      for (const theme of screens.THEMES) {
        const name = `${screen.key}-${viewport.width}x${viewport.height}-${theme}`;
        writeFileSync(join(from, `${name}.png`), name);
        if (screens.shouldScroll(screen, viewport)) writeFileSync(join(from, `${name}-scrolled.png`), name);
      }
    }
  }
  assert.equal(run(), 0);

  const folder = join(dir, '資産管理', '国内株式');
  const images = ['スマホ', 'PC', '大画面', 'PC-スクロール後', '大画面-スクロール後'].flatMap((size) => {
    const [width, state = ''] = size.split(/(?=-)/);
    return [`${width}-ライト${state}.png`, `${width}-ダーク${state}.png`];
  });
  assert.deepEqual(readdirSync(folder).filter((name) => name.endsWith('.png')).sort(), images.sort());
  assert.equal(readFileSync(join(folder, 'スマホ-ライト.png'), 'utf8'), 'asset-stock-390x844-light');

  const links = (path, pattern) =>
    [...readFileSync(path, 'utf8').matchAll(pattern)].map((match) => decodeURIComponent(match[1]));
  assert.deepEqual(links(join(folder, 'README.md'), /src="([^"]+)"/g).sort(), images.sort());
  assert.deepEqual(
    links(join(dir, 'README.md'), /\]\(([^)]+)\)/g),
    screens.SCREENS.map((screen) => screen.label.replaceAll('・', '/')),
  );

  rmSync(join(from, 'home-1280x800-light.png'));
  assert.notEqual(run(), 0);
});

test('詳細ダイアログはスマホだけで撮り、一覧は全幅で撮る', () => {
  for (const viewport of screens.VIEWPORTS) {
    for (const screen of screens.SCREENS) {
      assert.equal(screens.shouldShoot(screen, viewport),
        !screen.key.endsWith('-detail') || viewport.key.startsWith('sp-'));
    }
  }
});

test('スクロール後は対象画面の PC 幅だけで撮影・掲載する', () => {
  const list = screens.SCREENS.find((screen) => screen.scroll);
  const pc = screens.VIEWPORTS.find((viewport) => viewport.key.startsWith('pc-'));
  assert.equal(screens.shouldScroll(list, pc), true);
  assert.equal(screens.shouldScroll({}, pc), false);
  for (const mobile of screens.VIEWPORTS.filter((viewport) => viewport.key.startsWith('sp-'))) {
    assert.equal(screens.shouldScroll(list, mobile), false);
  }
});
