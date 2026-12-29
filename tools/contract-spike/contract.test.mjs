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
const withdrawal = readFileSync(new URL('withdrawal.contract', import.meta.url), 'utf8');
const money = readFileSync(new URL('money.types', import.meta.url), 'utf8');

function project(t, original = overtime, binding = 'payroll:qualifies') {
  const cwd = mkdtempSync(join(tmpdir(), 'contract-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const write = (file, text) => writeFileSync(join(cwd, file), text);
  write('old.contract', original);
  write('money.types', money);

  function run(program, args, status = 0) {
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT; // The generated Node test runs in its own runner.
    const result = spawnSync(program, args, { cwd, env, encoding: 'utf8', timeout: 30000 });
    if (result.error) throw result.error;
    assert.equal(result.status, status, result.stdout + result.stderr);
    return result.stdout + result.stderr;
  }
  const compile = (target, subject = binding, ...options) =>
    run(process.execPath, [cli, 'compile', 'old.contract', '--target', target, '--bind', subject, ...options]);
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
  assert.equal(run(process.execPath, [cli, 'plan', 'window.contract']).split('\n\n')[0],
    `window: 21 inputs
offset -10..=-3: valid false
offset -2..=2: valid true
offset 3..=10: valid false`);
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

const amounts = `${money}type Fee extends PositiveMoney { maximum 3 }`;

test('imported refinements restrict test inputs and reject an invalid result from a subject', t => {
  const { run, write, compile } = project(t, `import "fees.types"
    contract charge {
      input fee: Fee
      result charged: PositiveMoney
      ensure charged <= fee
    }`);
  write('fees.types', amounts);
  const plan = run(process.execPath, [cli, 'plan', 'old.contract']);
  assert.match(plan, /fee: Fee.*1\.\.=3 cents/);
  assert.match(plan, /charged: PositiveMoney.*1\.\.=2147483647 cents/);
  assert.match(plan, /exhaustion, 3 of 3/);
  write('check.test.mjs', compile('node-test', 'shop:charge'));
  write('shop.mjs', `import assert from 'node:assert/strict';
    const fees = [];
    export function charge(fee) { fees.push(fee); return fee; }
    process.on('exit', () => assert.deepEqual(fees, [1,2,3]));`);
  run(process.execPath, ['--test', 'check.test.mjs']);
  write('shop.mjs', 'export const charge = fee => 0;');
  assert.match(run(process.execPath, ['--test', 'check.test.mjs'], 1), /charged=0.*PositiveMoney/);
});

test('incompatible units cannot enter arithmetic, comparisons, result checks or state feedback', t => {
  const { run, write } = project(t);
  const prefix = `${amounts}
    type Duration { representation integer unit seconds minimum 1 maximum 3 }
    contract mix { input price: Fee input time: Duration `;
  for (const [body, flags] of [
    ['expect ok = price + time > 0', []],
    ['expect ok = time < price - 1', []],
    ['result amount: Fee ensure amount == time', []],
    ['result amount: Fee ensure amount == price', ['--start', 'time=1', '--steps', '2']],
  ]) {
    write('old.contract', `${prefix}${body} }`);
    const error = run(process.execPath, [cli, 'plan', 'old.contract', ...flags], 1);
    assert.match(error, /cents.*seconds|seconds.*cents/);
  }
});

test('type declarations reject duplicate names, empty or wider domains and changes of unit', t => {
  const { run, write } = project(t);
  for (const [declaration, error] of [
    ['type Money { representation integer }', /Duplicate.*Money/],
    ['type X extends Fee { maximum 0 }', /empty/],
    ['type X extends Fee { minimum 0 }', /widen/],
    ['type X extends Fee { unit seconds }', /unit/],
    ['type X extends Missing { minimum 1 }', /Unknown.*Missing/],
    ['type X { representation decimal }', /integer/],
    ['type X { representation integer minimum 0 minimum 1 }', /Duplicate.*minimum/],
  ]) {
    write('old.contract', `${amounts} ${declaration} ${overtime}`);
    assert.match(run(process.execPath, [cli, 'plan', 'old.contract'], 1), error);
  }
});

test('type renames preserve meaning but identical bounds do not hide a change of unit', t => {
  const source = `${amounts} contract sale { input price: Fee expect ok = price > 1 }`;
  const { diff, write, run } = project(t, source);
  assert.equal(diff(source.replaceAll('Fee', 'Cost')), 'sale: no change\n');
  assert.match(diff(source.replace('maximum 3', 'maximum 4')), /price 4: ok outside -> true/);
  write('new.contract', source.replace('unit cents', 'unit dollars'));
  assert.match(run(process.execPath, [cli, 'diff', 'old.contract', 'new.contract'], 1), /price.*cents.*dollars/);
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

test('plan and diff describe allowed results, not a preferred implementation', t => {
  const { run, diff } = project(t, withdrawal);
  const plan = run(process.execPath, [cli, 'plan', 'old.contract']);
  assert.match(plan, /^withdrawal: 20 input combinations/);
  assert.match(plan, /balance=4, request=3: remaining 1\.\.=3/);
  assert.equal(diff(withdrawal.replace('remaining <= balance', 'remaining <= balance + 0')),
    'withdrawal: no change\n');
  const changes = diff(withdrawal.replace(/^}/m, 'ensure remaining != 0 || balance != 4\n}'));
  assert.equal(changes, 'withdrawal: balance=4, request=4: remaining 0..=3 -> 1..=3\n');
});

test('report an impossible postcondition with its input before emitting a check', t => {
  const { run } = project(t, withdrawal.replace('balance == 0 || ', ''));
  const error = run(process.execPath, [cli, 'compile', 'old.contract', '--target', 'node-test',
    '--bind', 'bank:withdraw'], 1);
  assert.match(error, /no permitted remaining.*balance=0, request=1/i);
});

test('a result can have a hole even when its declared range spans all signed integers', t => {
  const contract = `contract skip {
    input x: 1..=1
    result y: -2147483648..=2147483647
    ensure y != x
  }`;
  const { run, diff } = project(t, contract);
  assert.match(run(process.execPath, [cli, 'plan', 'old.contract']),
    /x 1: y -2147483648\.\.=0 or 2\.\.=2147483647/);
  assert.equal(diff(contract.replace('y != x', 'y < x || y > x')), 'skip: no change\n');
});

test('an added input pair is distinct from a change in allowed outputs', t => {
  const contract = withdrawal.replace('maximum 4', 'maximum 0');
  const { diff } = project(t, contract);
  assert.equal(diff(contract.replace('maximum 4', 'maximum 5')),
    'withdrawal: balance=0, request=5: remaining outside -> 0\n');
});

test('a Boolean contract can compare inputs without overflowing a signed 32-bit sum', t => {
  const { run, compile, write } = project(t, `contract room {
    input used: 2147483646..=2147483647
    input extra: 0..=1
    expect fits = used + extra <= 2147483647
  }`, 'limit:fits');
  write('limit.rs', 'pub fn fits(a: i32, b: i32) -> bool { a.checked_add(b).is_some() }');
  write('check.rs', compile('rust-test'));
  run('rustc', ['--test', 'check.rs', '-o', 'check']);
  assert.match(run('./check', []), /1 passed/);
});

test('Node accepts both withdrawal strategies, but rejects a fractional or excessive payment', t => {
  const { write, run, compile } = project(t, withdrawal);
  const bank = readFileSync(new URL('bank.mjs', import.meta.url), 'utf8');
  write('bank.mjs', `${bank}\nexport const fractional = b => b / 2;`);
  for (const [symbol, failure] of [
    ['withdraw'], ['partial'],
    ['empty', /balance=2, request=1: remaining=0 violates .*balance - request/],
    ['fractional', /balance=1, request=1: remaining=0.5: expected an integer/],
  ]) {
    write('check.test.mjs', compile('node-test', `bank:${symbol}`));
    const result = run(process.execPath, ['--test', 'check.test.mjs'], failure ? 1 : 0);
    if (failure) assert.match(result, failure);
  }
});

test('Rust and Blood report both inputs when the subject rejects an exact withdrawal', t => {
  const { write, run, compile } = project(t, withdrawal, 'bank:withdraw');
  write('check.rs', compile('rust-test'));
  write('package.blood', 'Package { name: "bank" }');
  write('contract_tests.blood', compile('blood-test'));
  for (const wrong of [false, true]) {
    const body = `if r ${wrong ? '<' : '<='} b { b - r } else { ${wrong ? 'b' : '0'} }`;
    const fn = `pub fn withdraw(b: i32, r: i32) -> i32 { ${body} }`;
    write('bank.rs', fn);
    write('lib.blood', `namespace bank\n${fn}`);
    run('rustc', ['--test', 'check.rs', '-o', 'check']);
    const rust = run('./check', [], wrong ? 101 : 0);
    const blood = run('blood', ['test', '--engine', 'vm'], wrong ? 1 : 0);
    if (wrong) {
      for (const result of [rust, blood]) assert.match(result, /balance=1, request=1/);
    }
  }
});

test('Z3 searches for a violation, including a result outside the contract range', t => {
  const { write, run, compile } = project(t, withdrawal, 'bank:withdraw');
  write('check.smt2', compile('z3'));
  for (const expr of ['(ite (> b 0) (- b 1) 0)', '(- b r)']) {
    write('bank.smt2', `(define-fun withdraw ((b Int) (r Int)) Int ${expr})`);
    const result = run('z3', ['-model', 'check.smt2']);
    assert.match(result, expr.startsWith('(ite') ? /^unsat\s*$/ : /^sat\s/);
  }
});

test('Z3 cannot accept a fractional balance as an integer result', t => {
  const { write, run, compile } = project(t, withdrawal, 'bank:withdraw');
  write('check.smt2', compile('z3'));
  write('bank.smt2', '(define-fun withdraw ((b Int) (r Int)) Real (ite (> b 0) (- b 0.5) 0.0))');
  assert.match(run('z3', ['check.smt2'], 1), /sort mismatch|invalid function definition/i);
});

const large = withdrawal.replaceAll('maximum 4', 'maximum 1000000');

test('auto selects exhaustion at the budget and explains the loss of coverage above it', t => {
  const { run, write } = project(t);
  const plan = (...options) => run(process.execPath, [cli, 'plan', 'old.contract', ...options]);
  assert.match(plan('--budget', '169'), /exhaustion.*169/);
  assert.match(plan('--time-ms', '10', '--case-us', '100'), /property.*100.*169/);
  write('new.contract', overtime.replace('168', '169'));
  const change = run(process.execPath, [cli, 'diff', 'old.contract', 'new.contract', '--budget', '169']);
  assert.match(change, /outside -> true/);
  assert.match(change, /exhaustion -> property.*coverage/i);
  const error = run(process.execPath, [cli, 'compile', 'new.contract', '--target', 'node-test',
    '--bind', 'payroll:qualifies', '--mode', 'exhaustion', '--budget', '169'], 1);
  assert.match(error, /170.*169/);
});

test('boundary examples include both sides of the interior threshold', t => {
  const { run, write } = project(t);
  const testFile = run(process.execPath, [cli, 'compile', 'old.contract', '--target', 'node-test',
    '--bind', 'payroll:qualifies', '--mode', 'examples']);
  write('check.test.mjs', testFile);
  write('payroll.mjs', `
    import assert from 'node:assert/strict';
    const seen = [];
    export function qualifies(h) { seen.push(h); return h > 38; }
    process.on('exit', () => {
      for (const x of [0, 37, 38, 39, 168]) assert.ok(seen.includes(x));
      assert.ok(seen.length < 169);
    });`);
  run(process.execPath, ['--test', 'check.test.mjs']);
});

test('boundary cases also straddle a threshold on a sum of two inputs', t => {
  const { run, write } = project(t, `contract shipping {
    input items: 5..=100
    input fee: 10..=20
    expect free = items + fee >= 50
  }`);
  write('check.test.mjs', run(process.execPath, [cli, 'compile', 'old.contract',
    '--target', 'node-test', '--bind', 'shop:free', '--mode', 'examples']));
  write('shop.mjs', `
    import assert from 'node:assert/strict';
    const totals = new Set();
    export function free(x, y) { totals.add(x + y); return x + y >= 50; }
    process.on('exit', () => {
      for (const amount of [49, 50, 51]) assert.ok(totals.has(amount));
    });`);
  run(process.execPath, ['--test', 'check.test.mjs']);
});

test('a full pair of signed 32-bit ranges keeps its exact cardinality and can be reseeded', t => {
  const { run } = project(t, `contract order {
    input a: -2147483648..=2147483647
    input b: -2147483648..=2147483647
    expect less = a < b
  }`);
  assert.match(run(process.execPath, [cli, 'plan', 'old.contract']), /18446744073709551616 input combinations/);
  const checks = seed => run(process.execPath, [cli, 'compile', 'old.contract', '--seed', seed,
    '--target', 'node-test', '--bind', 'order:less']).split('\n').slice(1);
  assert.notDeepEqual(checks('1'), checks('2'));
  assert.match(run(process.execPath, [cli, 'plan', 'old.contract', '--seed', '4294967297'], 1), /seed/);
});

test('a trillion input pairs get a symbolic consistency check and an exact change witness', t => {
  const { run, diff, write } = project(t, large);
  const plan = run(process.execPath, [cli, 'plan', 'old.contract']);
  assert.match(plan, /1000001000000 input combinations/);
  assert.match(plan, /Z3.*every input/);
  assert.match(plan, /property.*256/);
  assert.match(plan, /boundary.*seed/);
  assert.equal(diff(large.replace('remaining <= balance', 'remaining <= balance + 0')),
    'withdrawal: no change\n');
  const change = diff(large.replace(/^}/m, 'ensure remaining != 0 || balance != 1000000\n}'));
  assert.match(change, /removed.*balance=1000000, request=1000000.*remaining=0/);
  write('bad.contract', large.replace(/^}/m, 'ensure balance != 543210\n}'));
  assert.match(run(process.execPath, [cli, 'plan', 'bad.contract'], 1), /No permitted remaining.*balance=543210/);
});

test('all native targets use the bounded plan and catch a bug at equal amounts', t => {
  const { run, compile, write } = project(t, large, 'bank:withdraw');
  const source = compile('node-test');
  assert.equal(source, compile('node-test'));
  write('check.test.mjs', source);
  write('bank.mjs', `
    import assert from 'node:assert/strict';
    const seen = new Set();
    export function withdraw(b, r) {
      seen.add(b + ':' + r);
      assert.ok(seen.size <= 256);
      return Math.max(0, b - r);
    }
    process.on('exit', () => assert.equal(seen.size, 256));`);
  run(process.execPath, ['--test', 'check.test.mjs']);
  write('bank.mjs', 'export const withdraw = (b, r) => b === r ? b : Math.max(b - r, 0);');
  const fn = 'pub fn withdraw(b: i32, r: i32) -> i32 { if b == r { b } else if b > r { b - r } else { 0 } }';
  write('bank.rs', fn);
  write('check.rs', compile('rust-test'));
  run('rustc', ['--test', 'check.rs', '-o', 'check']);
  write('package.blood', 'Package { name: "bank" }');
  write('lib.blood', `namespace bank\n${fn}`);
  write('contract_tests.blood', compile('blood-test'));
  const results = [
    run(process.execPath, ['--test', 'check.test.mjs'], 1),
    run('./check', [], 101),
    run('blood', ['test', '--engine', 'vm'], 1),
  ];
  for (const result of results) assert.match(result, /balance=(\d+), request=\1:/);
});

test('scenarios explain isolated violations and preserve a choice across a trillion pairs', t => {
  const { run } = project(t, large);
  const plan = run(process.execPath, [cli, 'plan', 'old.contract', '--mode', 'scenarios']);
  assert.match(plan, /scenarios, 4 of 1000001000000 inputs/);
  assert.match(plan, /balance=0, request=1.*remaining=0\n.*range.*rejects remaining=-1\n.*ensure_1.*rejects remaining=1/);
  assert.match(plan, /balance=2, request=1.*remaining=1\n.*ensure_2.*remaining >= .*balance - request.*rejects remaining=0/);
  assert.match(plan, /balance=1, request=1.*remaining=0\n.*ensure_3.*rejects remaining=1/);
  assert.match(plan, /balance=2, request=2.*remaining=0\.\.=1\n.*choice/);
});

test('a redundant clause has no independent violation; a disjoint result set stays disjoint', t => {
  const { run } = project(t, `contract gap {
    input x: -2..=0
    result y: -1..=1
    ensure y != 0 && y >= x
    ensure y >= -1
  }`);
  const plan = run(process.execPath, [cli, 'plan', 'old.contract', '--mode', 'scenarios']);
  assert.match(plan, /x=-2.*y=-1 or 1/);
  assert.match(plan, /ensure_2.*no independent violation/);
  assert.doesNotMatch(plan, /ensure_3/);
});

test('Boolean scenarios isolate comparisons, reuse shared inputs and require the whole pair', t => {
  const { run, write, compile } = project(t, `contract access {
    input age: 0..=100
    input member: 0..=1
    expect allowed = age >= 18 && member == 1
  }`);
  const args = [cli, 'plan', 'old.contract', '--mode', 'scenarios'];
  const plan = run(process.execPath, args);
  assert.match(plan, /scenarios, 3 of 202 inputs/);
  assert.match(plan, /age=17, member=1.*allowed=false/);
  assert.match(plan, /age=18, member=1.*allowed=true/);
  assert.match(plan, /age=18, member=0.*allowed=false/);
  assert.match(run(process.execPath, [...args, '--budget', '2'], 1), /3 calls.*2/);
  write('check.test.mjs', compile('node-test', 'site:allowed', '--mode', 'scenarios'));
  write('site.mjs', 'export const allowed = age => age >= 18;');
  assert.match(run(process.execPath, ['--test', 'check.test.mjs'], 1), /age=18, member=0: expected allowed=false/);
});

test('dependent comparisons still give runnable examples of both outcomes', t => {
  const { run } = project(t, overtime.replace('hours > 38', 'hours > 38 && hours >= 39'));
  const plan = run(process.execPath, [cli, 'plan', 'old.contract', '--mode', 'scenarios']);
  assert.match(plan, /no independent pair/);
  assert.match(plan, /eligible=true/);
  assert.match(plan, /eligible=false/);
});

test('named withdrawal scenarios allow both payment policies and detect overpayment on each target', t => {
  const { run, write, compile } = project(t, withdrawal);
  const checks = (target, fn) => compile(target, `bank:${fn}`, '--mode', 'scenarios');
  write('bank.mjs', readFileSync(new URL('bank.mjs', import.meta.url), 'utf8'));
  for (const fn of ['withdraw', 'partial', 'empty']) {
    write('check.test.mjs', checks('node-test', fn));
    const output = run(process.execPath, ['--test', 'check.test.mjs'], fn === 'empty' ? 1 : 0);
    assert.match(output, fn === 'empty' ? /not ok \d+ - withdrawal_ensure_2/ : /# pass 4/);
  }
  const fn = 'pub fn empty(b: i32, r: i32) -> i32 { b - b + r - r }';
  write('bank.rs', fn);
  write('check.rs', checks('rust-test', 'empty'));
  run('rustc', ['--test', 'check.rs', '-o', 'check']);
  write('package.blood', 'Package { name: "bank" }');
  write('lib.blood', `namespace bank\n${fn}`);
  write('contract_tests.blood', checks('blood-test', 'empty'));
  for (const output of [run('./check', [], 101), run('blood', ['test', '--engine', 'vm'], 1)]) {
    assert.match(output, /withdrawal_ensure_2/);
    assert.match(output, /balance=2, request=1: remaining=0/);
  }
});

const sequence = ['--start', 'balance=2', '--steps', '3'];

test('sequence plans count commands, report bounds on all permitted traces and charge every call', t => {
  const { run, write } = project(t, withdrawal);
  const args = [cli, 'plan', 'old.contract', ...sequence];
  const plan = run(process.execPath, args);
  assert.match(plan, /exhaustion, 64 of 64 command sequences, 192 calls/);
  assert.match(plan, /step 1: balance min=0, max=1/);
  assert.match(plan, /step 2: balance=0 for every permitted trace/);
  assert.match(plan, /step 3: balance=0 for every permitted trace/);
  assert.match(run(process.execPath, [...args, '--budget', '191', '--mode', 'exhaustion'], 1), /192 calls.*191/);
  write('old.contract', large);
  const bounded = run(process.execPath, args);
  assert.match(bounded, /scenarios, 2 of 1000000000000000000 command sequences, 6 calls/);
  assert.match(bounded, /request=2.*request=1.*request=1/);
  assert.match(run(process.execPath, [...args, '--budget', '5'], 1), /6 calls.*5/);
});

test('sequence planning rejects an invalid start or a permitted result outside the state domain', t => {
  const { run, write } = project(t, withdrawal);
  const plan = (start, status = 1) =>
    run(process.execPath, [cli, 'plan', 'old.contract', '--steps', '2', '--start', start], status);
  assert.match(plan('balance=5'), /balance.*0\.\.=4/);
  assert.match(plan('missing=2'), /missing/);
  write('old.contract', `contract shift {
    input shift: -1..=1
    input state: -2..=2
    result next: -3..=3
    ensure next == state + shift
  }`);
  assert.match(plan('state=-1'), /next=-?3.*outside.*state/);
  write('old.contract', withdrawal.replace('result remaining: Balance', 'result remaining: Money'));
  assert.match(plan('balance=2', 0), /step 2: balance=0/);
});

test('a fresh account sees each command sequence and its own previous result', t => {
  const { write, run, compile } = project(t, withdrawal);
  write('check.test.mjs', compile('node-test', 'bank:open', ...sequence, '--factory'));
  write('bank.mjs', `
    import assert from 'node:assert/strict';
    const histories = [];
    export function open(balance) {
      assert.equal(balance, 2);
      const history = [];
      histories.push(history);
      return request => {
        history.push(request);
        return balance = Math.max(0, balance - 1);
      };
    }
    process.on('exit', () => {
      assert.equal(histories.length, 64);
      assert.equal(new Set(histories.map(h => h.join(','))).size, 64);
      assert.ok(histories.every(h => h.length === 3));
    });`);
  run(process.execPath, ['--test', 'check.test.mjs']);
  write('bank.mjs', readFileSync(new URL('bank.mjs', import.meta.url), 'utf8'));
  write('check.test.mjs', compile('node-test', 'bank:open', ...sequence, '--factory', '--mode', 'scenarios'));
  run(process.execPath, ['--test', 'check.test.mjs']);
  write('check.test.mjs', compile('node-test', 'bank:stale', ...sequence, '--factory', '--mode', 'scenarios'));
  const failure = run(process.execPath, ['--test', 'check.test.mjs'], 1);
  assert.match(failure, /step 2: balance=1, request=1: remaining=1/);
});

test('stateful scenarios follow either legal path and check the third call in all native runners', t => {
  const { write, run, compile } = project(t, withdrawal);
  const checks = (target, fn) => compile(target, `bank:${fn}`, ...sequence, '--mode', 'scenarios');
  write('bank.mjs', readFileSync(new URL('bank.mjs', import.meta.url), 'utf8') +
    '\nexport const bad = (b, r) => b === 0 ? 1 : Math.max(b - r, 0);');
  for (const fn of ['withdraw', 'partial']) {
    write('check.test.mjs', checks('node-test', fn));
    run(process.execPath, ['--test', 'check.test.mjs']);
  }
  write('check.test.mjs', checks('node-test', 'bad'));
  const bad = 'pub fn bad(b: i32, r: i32) -> i32 { if b == 0 { 1 } else if b > r { b - r } else { 0 } }';
  write('bank.rs', bad);
  write('check.rs', checks('rust-test', 'bad'));
  run('rustc', ['--test', 'check.rs', '-o', 'check']);
  write('package.blood', 'Package { name: "bank" }');
  write('lib.blood', `namespace bank\n${bad}`);
  write('contract_tests.blood', checks('blood-test', 'bad'));
  for (const output of [run(process.execPath, ['--test', 'check.test.mjs'], 1),
    run('./check', [], 101), run('blood', ['test', '--engine', 'vm'], 1)]) {
    assert.match(output, /step 3: balance=0, request=1: remaining=1/);
  }
});

test('Z3 finds a model violation only after the faulty state is reachable', t => {
  const { write, run, compile } = project(t, withdrawal);
  const query = steps => {
    write('trace.smt2', compile('z3', 'bank:pay', '--start', 'balance=2', '--steps', steps));
    return run('z3', ['-model', 'trace.smt2']);
  };
  write('bank.smt2', '(define-fun pay ((b Int) (r Int)) Int (ite (> b 0) (- b 1) 1))');
  assert.match(query('2'), /^unsat\s*$/);
  assert.match(query('3'), /^sat\s+.*request/s);
  write('bank.smt2', '(define-fun pay ((b Int) (r Int)) Int (ite (> b 0) (- b 1) 0))');
  assert.match(query('3'), /^unsat\s*$/);
  write('bank.smt2', '(define-fun pay ((b Int) (r Int)) Int (- 1))');
  assert.match(query('3'), /^sat\s/);
});

test('the Rust factory takes the state separately from the other inputs in declaration order', t => {
  const { write, run, compile } = project(t, `contract meter {
    input left: 0..=1
    input value: -2..=2
    input right: 2..=3
    result next: -2..=2
    ensure next == left - right || next == value
  }`);
  write('meter.rs', `pub fn open(initial: i32) -> impl FnMut(i32, i32) -> i32 {
    let mut value = initial;
    move |left, right| {
      if left == 1 { value = left - right; }
      value
    }
  }`);
  write('check.rs', compile('rust-test', 'meter:open', '--factory', '--start', 'value=-1', '--steps', '2'));
  run('rustc', ['--test', 'check.rs', '-o', 'check']);
  assert.match(run('./check', []), /16 passed/);
});
