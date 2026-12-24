import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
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

test('最新画像の目録は撮影した画面・幅・配色・スクロールだけを案内する', (t) => {
  const dir = fixture(t);
  const files = [
    'asset-stock-390x844-light.png',
    'asset-stock-1280x800-dark.png',
    'asset-stock-1280x800-dark-scrolled.png',
  ];
  for (const file of files) writeFileSync(join(dir, file), '');
  execFileSync(process.execPath, [
    'ui-shots/latest-readme.mjs', '--dir', dir, '--commit', 'abc', '--date', '2026-01-01',
  ], { cwd: import.meta.dirname });
  const readme = readFileSync(join(dir, 'README.md'), 'utf8');
  assert.doesNotMatch(readme, /asset-fund|1920/);
  assert.deepEqual(readme.match(/[\w-]+\.png/g)?.sort(), files.sort());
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
