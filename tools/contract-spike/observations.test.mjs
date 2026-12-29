// These checks exercise the experimental compiler, not product Rules.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('contract.mjs', import.meta.url));
const contract = `import "money.types"
type Balance extends Money { maximum 2 }
contract payout {
  input balance: Balance
  input request: PositiveMoney
  result remaining: Balance
  ensure remaining <= balance
  ensure remaining >= balance - request
  ensure balance == 0 || remaining < balance
  observe ledger: PositiveMoney[] {
    ensure ledger.count <= 1
    ensure ledger.sum == balance - remaining
  }
}`;

function example(t, source = contract) {
  const cwd = mkdtempSync(join(tmpdir(), 'observations-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const write = (file, text) => writeFileSync(join(cwd, file), text);
  write('money.types', readFileSync(new URL('money.types', import.meta.url)));
  write('payout.contract', source);
  const evidence = join(cwd, 'calls.jsonl');
  function run(args, status = 0) {
    const env = { ...process.env, CONTRACT_EVIDENCE: evidence };
    delete env.NODE_TEST_CONTEXT;
    const res = spawnSync(process.execPath, args, { cwd, env, encoding: 'utf8', timeout: 15000 });
    assert.equal(res.status, status, res.error?.message ?? res.stdout + res.stderr);
    return res.stdout + res.stderr;
  }
  const compile = (target, ...opts) => [cli, 'compile', 'payout.contract', '--target', target,
    '--bind', 'bank:pay', ...opts];
  function checkTest(source, status) {
    write('check.test.mjs', source);
    const output = run(['--test', 'check.test.mjs'], status);
    const calls = readFileSync(evidence, 'utf8').trim().split('\n').map(line => JSON.parse(line));
    return { output, calls };
  }
  function execute(subject, status, ...flags) {
    write('bank.mjs', subject);
    return checkTest(run(compile('node-test', '--observer', 'bank:watch', ...flags)), status);
  }
  return { run, write, compile, execute, checkTest };
}

const bank = `
  const ledger = [];
  export function pay(balance, request) {
    const amount = Math.min(1, balance);
    if (amount) ledger.push(amount);
    return balance - amount;
  }
  export function watch() {
    const start = ledger.length;
    return () => ({ ledger: ledger.slice(start) });
  }`;
const sequence = ['--start', 'balance=2', '--steps', '3', '--mode', 'scenarios'];

test('the observer measures each step once, including an empty ledger after depletion', t => {
  const { calls } = example(t).execute(bank, 0, ...sequence);
  assert.deepEqual(calls.slice(0, 3).map(c => [c.step, c.inputs.balance, c.result, c.observations.ledger]),
    [[1, 2, 1, [1]], [2, 1, 0, [1]], [3, 0, 0, []]]);
  assert.equal(new Set(calls.map(c => c.call)).size, calls.length);
  assert.equal(new Set(calls.map(c => c.run)).size, 1);
  assert.ok(calls.every(c => c.verdict === 'pass' && c.run && c.subject === 'bank:pay'));
});

test('a correct balance does not hide duplicate ledger writes or a wrong amount', t => {
  for (const [args, clause] of [['amount, amount', 'ledger.count'], ['2', 'ledger.sum']]) {
    const { output, calls } = example(t).execute(bank.replace('push(amount)', `push(${args})`), 1, ...sequence);
    assert.equal(calls[0].result, 1);
    assert.equal(calls[0].verdict, 'fail');
    assert.deepEqual(calls[0].checks, { remaining: 'pass', ledger: 'fail' });
    assert.ok(calls[0].failures.some(f => f.includes(clause)));
    assert.ok(output.includes(clause));
  }
});

test('an observer outage cannot hide a bad return or turn an unknown into an empty list', t => {
  const { calls } = example(t).execute(bank
    .replace('return balance - amount', 'return -1')
    .replace('const start = ledger.length;', 'throw Error("offline");'), 1, ...sequence);
  assert.equal(calls[0].verdict, 'fail');
  assert.deepEqual(calls[0].checks, { remaining: 'fail', ledger: 'inconclusive' });
  assert.match(calls[0].observerError, /offline/);
  assert.deepEqual(calls[0].observations, {});
});

test('the ledger adapter detects two writes even when the subject returns the correct value', t => {
  const read = file => readFileSync(new URL(file, import.meta.url), 'utf8');
  const { run, write, checkTest } = example(t, read('payout.contract'));
  write('payout.mjs', read('payout.mjs'));
  write('ledger.mjs', read('ledger.mjs'));
  const build = fn => run([cli, 'compile', 'payout.contract', '--target', 'node-test',
    '--bind', `payout:${fn}`, '--observer', 'ledger:watch']);
  const { calls } = checkTest(build('pay'), 0);
  assert.equal(calls.length, 20);
  const records = checkTest(build('duplicate'), 1).calls;
  const failed = records.at(-1);
  const passed = calls.find(c => c.inputs.balance === failed.inputs.balance && c.inputs.request === failed.inputs.request);
  assert.notEqual(passed.run, failed.run);
  assert.equal(passed.result, failed.result);
  assert.deepEqual(passed.observations.ledger, [1]);
  assert.deepEqual(failed.observations.ledger, [1, 1]);
  assert.deepEqual(failed.checks, { remaining: 'pass', ledger: 'fail' });
});

test('an absent observation is inconclusive; an observed empty or invalid ledger fails', t => {
  for (const [value, verdict] of [['undefined', 'inconclusive'], ['[]', 'fail'], ['[0, 1]', 'fail']]) {
    const { calls, output } = example(t).execute(bank.replace('ledger.slice(start)', value), 1, ...sequence);
    assert.equal(calls[0].verdict, verdict);
    assert.match(output, /ledger/);
    if (value === 'undefined') assert.deepEqual(calls[0].missing, ['ledger']);
    if (value === '[0, 1]') assert.match(output, /PositiveMoney/);
  }
});

test('a scalar observation and an effect list come from the same call', t => {
  const source = contract.replace('contract payout', 'type Duration { representation integer unit ms minimum 0 } contract payout')
    .replace(/\n}$/, '\n  observe elapsed: Duration { ensure elapsed < 200 }\n}');
  const { calls } = example(t, source).execute(bank.replace('({ ledger:', '({ elapsed: 200, ledger:'), 1, '--budget', '1');
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0].observations, { ledger: [], elapsed: 200 });
  assert.match(calls[0].failures.join(' '), /elapsed < 200/);
});

test('a plan states what needs a runtime observer and other targets cannot silently omit it', t => {
  const { run, write, compile } = example(t);
  const plan = run([cli, 'plan', 'payout.contract']);
  assert.match(plan, /runtime.*ledger.*PositiveMoney\[\]/i);
  assert.match(run(compile('node-test'), 1), /--observer/);
  for (const target of ['z3', 'rust-test', 'blood-test']) {
    assert.match(run(compile(target), 1), /observations/);
  }
  write('other.contract', contract.replace('count <= 1', 'count <= 2'));
  assert.match(run([cli, 'diff', 'payout.contract', 'other.contract'], 1), /observations/);
  write('payout.contract', contract.replace('ledger.sum', 'ledger.count'));
  assert.match(run([cli, 'plan', 'payout.contract'], 1), /unitless.*cents/);
});
