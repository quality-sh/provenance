// These tests check the experiment. They do not approve product behaviour.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('contract.mjs', import.meta.url));
const overtime = readFileSync(new URL('overtime.contract', import.meta.url), 'utf8');

function project(t) {
  const cwd = mkdtempSync(join(tmpdir(), 'contract-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const write = (file, text) => writeFileSync(join(cwd, file), text);
  write('old.contract', overtime);

  function run(program, args, status = 0) {
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT; // The generated Node test runs in its own runner.
    const result = spawnSync(program, args, { cwd, env, encoding: 'utf8', timeout: 30000 });
    if (result.error) throw result.error;
    assert.equal(result.status, status, result.stdout + result.stderr);
    return result.stdout + result.stderr;
  }
  const compile = (target, file = 'old.contract') =>
    run(process.execPath, [cli, 'compile', file, '--target', target, '--bind', 'payroll:qualifies']);
  const diff = next => {
    write('new.contract', next);
    return run(process.execPath, [cli, 'diff', 'old.contract', 'new.contract']);
  };
  return { write, run, compile, diff };
}

test('plan shows the complete partition, including both ends of a signed range', t => {
  const { write, run } = project(t);
  write('window.contract', `contract window {
    input offset: -10..=10
    expect valid = offset >= -2 && offset < 3
  }`);
  assert.equal(run(process.execPath, [cli, 'plan', 'window.contract']),
    `window: 21 inputs
offset -10..=-3: valid false
offset -2..=2: valid true
offset 3..=10: valid false
`);
});

test('a threshold change affects exactly two inputs; equivalent predicates have no delta', t => {
  const { diff } = project(t);
  assert.equal(diff(overtime.replace('38', '40')), 'overtime: hours 39..=40: eligible true -> false\n');
  assert.equal(diff(overtime.replace('> 38', '>= 39')), 'overtime: no change\n');
});

test('the diff separates a change of scope from a change of result', t => {
  const { diff } = project(t);
  assert.equal(diff(overtime.replace('0..=168', '-1..=167')),
    'overtime: hours -1: eligible outside -> false\novertime: hours 168: eligible true -> outside\n');
});

test('a typo, empty domain or extra declaration prevents generation', t => {
  const { write, run } = project(t);
  for (const [change, diagnostic] of [
    [overtime.replace('hours >', 'days >'), /days/],
    [overtime.replace('0..=168', '1..=0'), /empty/],
    [overtime.replace('}', 'source = agreement\n}'), /source/],
    [overtime + 'requirement payroll', /requirement/],
  ]) {
    write('bad.contract', change);
    assert.match(run(process.execPath, [cli, 'plan', 'bad.contract'], 1), diagnostic);
  }
});

test('Node calls the independent subject once for every hour and detects an inclusive cutoff', t => {
  const { write, run, compile } = project(t);
  write('check.test.mjs', compile('node-test'));
  write('payroll.mjs', `
    import assert from 'node:assert/strict';
    const seen = new Set();
    export function qualifies(h) { seen.add(h); return h >= 39; }
    process.on('exit', () => assert.deepEqual([...seen], Array.from({ length: 169 }, (_, i) => i)));
  `);
  const args = ['--test', 'check.test.mjs'];
  run(process.execPath, args);
  write('payroll.mjs', 'export const qualifies = h => h >= 38;');
  assert.match(run(process.execPath, args, 1), /hours=38/);
});

test('Rust tests the linked function and gives the failing input', t => {
  const { write, run, compile } = project(t);
  write('check.rs', compile('rust-test'));
  for (const cutoff of [39, 38]) {
    write('payroll.rs', `pub fn qualifies(h: i32) -> bool { h >= ${cutoff} }`);
    run('rustc', ['--test', 'check.rs', '-o', 'check']);
    const result = run('./check', [], cutoff === 39 ? 0 : 101);
    assert.match(result, cutoff === 39 ? /1 passed/ : /hours=38/);
  }
});

test('Blood checks the same boundary in the subject namespace', t => {
  const { write, run, compile } = project(t);
  write('package.blood', 'Package { name: "payroll" }');
  write('contract_tests.blood', compile('blood-test'));
  for (const cutoff of [39, 38]) {
    write('lib.blood', `namespace payroll\npub fn qualifies(h: i32) -> bool { h >= ${cutoff} }`);
    run('blood', ['check']);
    const result = run('blood', ['test', '--engine', 'vm'], cutoff === 39 ? 0 : 1);
    assert.match(result, cutoff === 39 ? /passed=1/ : /hours=38/);
  }
});

test('Z3 finds a counterexample in the supplied model only for the wrong cutoff', t => {
  const { write, run, compile } = project(t);
  write('check.smt2', compile('z3'));
  for (const cutoff of [39, 38]) {
    write('payroll.smt2', `(define-fun qualifies ((h Int)) Bool (>= h ${cutoff}))`);
    const result = run('z3', ['-model', 'check.smt2']);
    assert.match(result, cutoff === 39 ? /^unsat\s*$/ : /^sat\s+.*hours \(\) Int\s+38\)/s);
  }
});
