// These checks test the domain-law experiment. They do not approve product behaviour.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('contract.mjs', import.meta.url));
const bank = `import "money.types"
domain closed_bank {
  state balances: Money[]
  state in_transit: Money[]
  conserve balances.sum + in_transit.sum
}`;
const opening = { balances: [7, 3], in_transit: [] };
const pending = { balances: [3, 3], in_transit: [4] };
const settled = { balances: [3, 7], in_transit: [] };

function project(t, source = bank) {
  const cwd = mkdtempSync(join(tmpdir(), 'laws-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const write = (file, text) => writeFileSync(join(cwd, file), text);
  const copy = file => write(file, readFileSync(new URL(file, import.meta.url)));
  copy('money.types');
  write('bank.domain', source);
  function run(args, status = 0) {
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT;
    const result = spawnSync(process.execPath, args, { cwd, env, encoding: 'utf8', timeout: 10000 });
    assert.equal(result.status, status, result.error?.message ?? result.stdout + result.stderr);
    return result.stdout + result.stderr;
  }
  function check(history, status = 0) {
    write('history.json', JSON.stringify(history));
    return run([cli, 'check', 'bank.domain', 'history.json'], status);
  }
  return { run, check, copy, write };
}

test('the law derives a check for every observed change, independent of the number of steps', t => {
  const { run, check } = project(t);
  const plan = run([cli, 'plan', 'bank.domain']);
  assert.match(plan, /before\.balances\.sum \+ before\.in_transit\.sum == after\.balances\.sum \+ after\.in_transit\.sum/);
  assert.match(check([opening, settled]), /1 observed transition/);
  assert.match(check([opening, pending, settled]), /2 observed transitions/);
  // Conservation does not require progress or determine the recipient.
  assert.match(check([opening, opening]), /1 observed transition/);
  assert.match(check([opening, { balances: [3, 3, 4], in_transit: [] }]), /1 observed transition/);
});

test('a later repair cannot hide a loss or a double credit', t => {
  const { check } = project(t);
  assert.match(check([opening, { ...pending, in_transit: [] }, settled], 1),
    /transition 1.*10 -> 6 cents.*-4/);
  assert.match(check([opening, pending, { ...settled, in_transit: [4] }, settled], 1),
    /transition 2.*10 -> 14 cents.*\+4/);
});

test('missing observations are inconclusive; a type violation fails even if the total agrees', t => {
  const { check } = project(t);
  assert.match(check([opening], 1), /inconclusive.*two states/);
  assert.match(check([opening, { balances: [3, 7] }], 1), /inconclusive.*in_transit/);
  assert.match(check([opening, { balances: [-1, 11], in_transit: [] }], 1), /balances.*Money/);
});

test('a conservation law can combine lists and scalars of the same unit only', t => {
  const { check, write, run } = project(t, bank.replace('in_transit: Money[]', 'in_transit: Money')
    .replace('in_transit.sum', 'in_transit'));
  assert.match(check([{ ...opening, in_transit: 0 }, { ...pending, in_transit: 4 }]), /1 observed transition/);
  write('bank.domain', bank.replace('in_transit.sum', 'in_transit.count'));
  assert.match(run([cli, 'plan', 'bank.domain'], 1), /cents.*unitless/);
  write('bank.domain', bank.replace('balances.sum', 'unknown.sum'));
  assert.match(run([cli, 'plan', 'bank.domain'], 1), /unknown/);
});

test('one domain compiles against direct updates and a journal, including a lost payment', t => {
  const { run, copy, write } = project(t);
  copy('closed_bank.domain');
  copy('transfers.mjs');
  for (const name of ['direct', 'journal', 'lost']) {
    write('check.test.mjs', run([cli, 'compile', 'closed_bank.domain', '--target', 'node-test',
      '--bind', `transfers:${name}`]));
    const output = run(['--test', 'check.test.mjs'], name === 'lost' ? 1 : 0);
    assert.match(output, name === 'lost' ? /10 -> 6 cents/ : /# pass 1/);
  }
});
