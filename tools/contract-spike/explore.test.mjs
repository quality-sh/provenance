// These examples test the experiment, not a product Rule.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('contract.mjs', import.meta.url));
const settlement = readFileSync(new URL('settlement.domain', import.meta.url), 'utf8');

function project(t, source = settlement) {
  const cwd = mkdtempSync(join(tmpdir(), 'explore-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const write = (file, data) => writeFileSync(join(cwd, file), data);
  write('money.types', readFileSync(new URL('money.types', import.meta.url)));
  write('model.domain', source);
  function run(args, status = 0) {
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT;
    const result = spawnSync(process.execPath, args, { cwd, env, encoding: 'utf8', timeout: 15000 });
    assert.equal(result.status, status, result.error?.message ?? result.stdout + result.stderr);
    return result.stdout + result.stderr;
  }
  const explore = (...args) => JSON.parse(run([cli, 'explore', 'model.domain', ...args]));
  function check(history, status = 0) {
    write('history.json', JSON.stringify(history));
    return run([cli, 'check', 'model.domain', 'history.json'], status);
  }
  return { write, run, explore, check };
}

test('two outcomes for one payment reveal a wrong credit without a query about recipients', t => {
  const { explore, check } = project(t, settlement.replace(/  law destination:.*/, ''));
  const { outcomes, histories } = explore();
  assert.equal(outcomes, 'multiple');
  const [a, b] = histories;
  assert.deepEqual(a.facts, b.facts);
  assert.deepEqual(a.states[0], b.states[0]);
  const { sender, recipient, amount } = a.facts;
  assert.notEqual(sender, recipient);
  assert.equal(amount, 1);
  const third = ['ada', 'bea', 'cy'].find(x => x !== sender && x !== recipient);
  const paid = [];
  for (const history of histories) {
    assert.match(check(history), /1 observed transition/);
    const [start, end] = history.states;
    assert.equal(start.balance[sender], 1);
    assert.equal(end.balance[sender], 0);
    paid.push([end.balance[recipient], end.balance[third]]);
  }
  assert.deepEqual(paid.sort(), [[0, 1], [1, 0]]);
});

test('the destination law excludes a replayable violation and still allows payment', t => {
  const { explore, check, run, write } = project(t);
  const report = explore();
  assert.equal(report.outcomes, 'at most one');
  const [valid] = report.histories;
  assert.match(check(valid), /1 observed transition/);
  const weak = explore('--without', 'destination');
  assert.equal(weak.outcomes, 'multiple');
  assert.match(check(weak.counterexample, 1), /transition 1.*destination/);
  write('subject.mjs', `export const history = () => (${JSON.stringify(weak.counterexample)});`);
  write('generated.test.mjs', run([cli, 'compile', 'model.domain', '--target', 'node-test',
    '--bind', 'subject:history']));
  assert.match(run(['--test', 'generated.test.mjs'], 1), /transition 1.*destination/);
});

test('a fourth account permits transfers between bystanders even with destination enforced', t => {
  const four = settlement.replace('ada bea cy', 'ada bea cy dee');
  const { explore, check, write, run } = project(t, four);
  const { outcomes, histories: [a, b] } = explore();
  assert.equal(outcomes, 'multiple');
  for (const history of [a, b]) assert.match(check(history), /1 observed transition/);
  const changed = Object.keys(a.states[1].balance)
    .filter(id => a.states[1].balance[id] !== b.states[1].balance[id]);
  assert.equal(changed.length, 2);
  assert.ok(changed.every(id => id !== a.facts.sender && id !== a.facts.recipient));

  write('model.domain', four.replace('  law debit:', `  law isolation: preserve balance except sender recipient
  law debit:`));
  assert.match(run([cli, 'plan', 'model.domain']), /isolation: preserve balance except sender recipient/);
  const isolated = explore('--without', 'destination');
  assert.equal(isolated.outcomes, 'at most one');
  assert.equal(isolated.counterexample, null);
  assert.match(check(isolated.histories[0]), /1 observed transition/);
  assert.match(check(explore('--without', 'isolation').counterexample, 1), /isolation failed/);
});

test('identities can have the same names as aggregates', t => {
  const { explore, check } = project(t, `domain warehouse {
    entity Bin { sum count }
    fact selected: Bin
    state stock: 0..=5[Bin]
    law restock: after.stock[selected] == before.stock[selected] + 1
    law isolation: preserve stock except selected
  }`);
  const { outcomes, histories } = explore();
  assert.equal(outcomes, 'at most one');
  assert.match(check(histories[0]), /1 observed transition/);
  const { facts, states } = histories[0];
  assert.equal(states[1].stock[facts.selected], 1);
  assert.equal(Object.values(states[1].stock).reduce((a, b) => a + b), 1);
});

test('an inconsistent model cannot pass as deterministic; a redundant law has no witness', t => {
  const { run, write, explore } = project(t, `domain inventory {
    state units: -2..=2
    conserve units
    law frozen: before.units == after.units
  }`);
  const report = explore('--without', 'frozen');
  assert.equal(report.outcomes, 'at most one');
  assert.equal(report.counterexample, null);
  assert.match(run([cli, 'explore', 'model.domain', '--without', 'absent'], 1), /Unknown law: absent/);
  write('model.domain', 'domain empty { state n: 0..=1 conserve n law grow: after.n > before.n }');
  assert.match(run([cli, 'explore', 'model.domain'], 1), /No permitted transition/);
  write('model.domain', 'domain open { state counts: 0..=1[] conserve counts.sum }');
  assert.match(run([cli, 'explore', 'model.domain'], 1), /unbounded list/);
});

test('identity, unit and key checks reject invalid comparisons and incomplete evidence', t => {
  const { check, write, run } = project(t);
  const facts = { sender: 'ada', recipient: 'bea', amount: 1 };
  const states = [{ balance: { ada: 1, bea: 0, cy: 0 } }, { balance: { ada: 0, bea: 1 } }];
  assert.match(check({ facts, states }, 1), /inconclusive.*balance lacks cy/);
  assert.match(check({ facts: { ...facts, sender: 'eve' }, states }, 1), /sender.*Account/);
  states[1].balance.cy = 0;
  states[1].balance.dee = 0;
  assert.match(check({ facts, states }, 1), /balance.dee/);
  for (const [source, error] of [
    [settlement.replace('sender != recipient', 'sender < recipient'), /identit/],
    [settlement.replace('sender != recipient', 'sender != amount'), /Account/],
    [settlement.replace('fact sender: Account', 'entity Person { ada bea cy } fact sender: Person'), /Person.*Account/],
    [settlement.replace('balance[sender]', 'balance[amount]'), /amount.*Account/],
    [settlement.replace('sender != recipient', 'preserve balance except amount'), /amount.*Account/],
    [settlement.replace('amount: PositiveMoney', 'amount: 1..=3'), /incompatible units/],
    [settlement.replace('ada bea cy', 'ada ada'), /Duplicate.*ada/],
  ]) {
    write('model.domain', source);
    assert.match(run([cli, 'plan', 'model.domain'], 1), error);
  }
});
