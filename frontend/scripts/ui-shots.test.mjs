import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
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

test('最新画像を画面ごとのフォルダへ並べ、撮った画像だけを README に出す', (t) => {
  const from = fixture(t);
  const dir = join(fixture(t), 'latest');
  for (const file of [
    'asset-stock-390x844-light.png',
    'asset-stock-1280x800-dark.png',
    'asset-stock-1280x800-dark-scrolled.png',
    'home-1280x800-light.png',
  ]) writeFileSync(join(from, file), file);
  mkdirSync(join(dir, '前回だけの画面'), { recursive: true });
  execFileSync(process.execPath, [
    'ui-shots/latest-folders.mjs', '--from', from, '--dir', dir, '--commit', 'abc', '--date', '2026-01-01',
  ], { cwd: import.meta.dirname });

  assert.deepEqual(readdirSync(dir).sort(), ['README.md', 'ホーム', '資産管理'].sort());
  const folder = join(dir, '資産管理', '国内株式');
  const images = ['PC-ダーク-スクロール後.png', 'PC-ダーク.png', 'スマホ-ライト.png'];
  assert.deepEqual(readdirSync(folder).sort(), ['README.md', ...images].sort());
  assert.equal(readFileSync(join(folder, 'スマホ-ライト.png'), 'utf8'), 'asset-stock-390x844-light.png');

  const links = (path, pattern) =>
    [...readFileSync(path, 'utf8').matchAll(pattern)].map((match) => decodeURIComponent(match[1]));
  assert.deepEqual(links(join(folder, 'README.md'), /src="([^"]+)"/g).sort(), images.sort());
  assert.deepEqual(links(join(dir, 'README.md'), /\]\(([^)]+)\)/g), ['ホーム', '資産管理/国内株式']);
});

test('並べる画像がなければ、今の latest を残して失敗する', (t) => {
  const from = fixture(t);
  const dir = fixture(t);
  writeFileSync(join(from, 'home-1024x768-light.png'), '');
  writeFileSync(join(dir, '今の画像.png'), '');
  for (const source of [from, join(from, 'ない')]) {
    const { status } = spawnSync(process.execPath, [
      'ui-shots/latest-folders.mjs', '--from', source, '--dir', dir, '--commit', 'abc', '--date', '2026-01-01',
    ], { cwd: import.meta.dirname });
    assert.notEqual(status, 0);
    assert.deepEqual(readdirSync(dir), ['今の画像.png']);
  }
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
