'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

test('Worker Tail は定期実行、警告、例外の code と cd をすべて伏せる', () => {
  const workflow = fs.readFileSync(path.join(__dirname, '../workflows/worker-tail.yml'), 'utf8');
  const filter = workflow.match(/jq -c '([^']+)' tail-out\/raw\.jsonl/);
  assert.ok(filter);
  const input = [
    { event: { cron: '0 * * * *' }, logs: [{ level: 'info', message: ['code=ZZ9A.T, cd=ZZ00000X'] }] },
    { logs: [{ level: 'warn', message: ['cd=ZZ00000Y code=XX1B'] }], exceptions: [{ message: 'cd=ZZ00000Z' }] },
  ];
  const output = execFileSync('jq', ['-c', filter[1]], {
    input: input.map(event => JSON.stringify(event)).join('\n'),
    encoding: 'utf8',
  });
  const [scheduled, warning] = output.trim().split('\n').map(JSON.parse);
  assert.equal(scheduled.logs[0].message[0], 'code=****, cd=****');
  assert.equal(warning.logs[0].message[0], 'cd=**** code=****');
  assert.equal(warning.exceptions[0].message, 'cd=****');
});
