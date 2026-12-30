import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { diff, parse, plan } from './domain.mjs';
import { compile } from './targets.mjs';
import { coverageChange, explain, policy, select } from './planner.mjs';
import { stateInput } from './sequences.mjs';
import { describeTypes } from './types.mjs';
import { checkHistory, compileLaws, planLaws } from './laws.mjs';
import { explore } from './explore.mjs';

const usage = `node contract.mjs plan FILE
node contract.mjs diff BEFORE AFTER
node contract.mjs compile FILE --target node-test|rust-test|blood-test|z3 --bind module:function

Domain laws:
node contract.mjs plan DOMAIN
node contract.mjs explore DOMAIN [--without LAW]
node contract.mjs check DOMAIN HISTORY.json
node contract.mjs compile DOMAIN --target node-test --bind module:history

Native verification options for plan, diff and compile:
  --mode auto|exhaustion|examples|property|scenarios  --budget CALLS (default 256)
  --time-ms MILLISECONDS --case-us MICROSECONDS  --seed INTEGER (default 1)
  --observer module:function  Measure each call in an observed Node contract

Command sequences for plan and compile:
  --start INPUT=VALUE --steps N  (1 to 16)
  --mode auto|exhaustion|scenarios  (native tests only)
  --factory  Bind a Node or Rust function that opens a fresh subject per sequence`;

function load(path) {
  try {
    return parse(readFileSync(path, 'utf8'), file => readFileSync(join(dirname(path), file), 'utf8'));
  } catch (error) {
    throw Error(`${path}: ${error.message}`);
  }
}

function main() {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: {
      target: { type: 'string' }, bind: { type: 'string' }, help: { type: 'boolean' },
      observer: { type: 'string' },
      without: { type: 'string' },
      mode: { type: 'string' }, seed: { type: 'string' }, budget: { type: 'string' },
      'time-ms': { type: 'string' }, 'case-us': { type: 'string' },
      start: { type: 'string' }, steps: { type: 'string' }, factory: { type: 'boolean' },
    },
  });
  const [command, file, other] = positionals;
  if (values.help) return usage;
  const { target, bind, factory, observer, ...options } = values;
  if (!file || !['plan', 'check', 'diff', 'compile', 'explore'].includes(command)) throw Error(usage);
  const spec = load(file);
  if (command === 'explore') {
    if (!spec.laws || positionals.length !== 2 || Object.keys(values).some(key => key !== 'without')) {
      throw Error('Use explore DOMAIN [--without LAW]');
    }
    return JSON.stringify(explore(spec, values.without), null, 2);
  }
  if (values.without !== undefined) throw Error('--without requires explore');
  if (spec.laws) {
    if (command === 'plan' && !other && !Object.keys(values).length) return planLaws(spec);
    if (command === 'check' && positionals.length === 3 && !Object.keys(values).length) {
      return checkHistory(spec, JSON.parse(readFileSync(other, 'utf8')));
    }
    if (command === 'compile' && !other && target === 'node-test' && bind && Object.keys(values).length === 2) {
      return compileLaws(spec, bind);
    }
    throw Error('For a domain use plan, explore, check HISTORY.json or compile --target node-test --bind module:history');
  }
  if (factory && (!options.start || !['node-test', 'rust-test'].includes(target))) {
    throw Error('--factory requires a Node or Rust sequence test');
  }
  if (command === 'compile' && positionals.length === 2 && target && bind) {
    if (target === 'z3' && Object.keys(options).some(key => !['start', 'steps'].includes(key))) {
      throw Error('Native test options do not apply to Z3');
    }
    if (spec.observations.length && target !== 'node-test') {
      throw Error(`${target} cannot check runtime observations. Select node-test.`);
    }
    if (observer !== undefined && !spec.observations.length) throw Error('No observations declared');
    if (spec.observations.length && !/^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/.test(observer)) {
      throw Error('Runtime observations require --observer module:function');
    }
    const settings = policy(options);
    if (target === 'z3') {
      const sequence = settings.start && { ...stateInput(spec, settings.start), steps: settings.steps };
      return compile(spec, target, bind, { sequence });
    }
    return compile(spec, target, bind, select(spec, settings), factory, observer);
  }
  if (target || bind || observer !== undefined) throw Error(usage);
  const settings = policy(options);
  if (command === 'plan' && positionals.length === 2) {
    const selection = select(spec, settings);
    const summary = selection.sequence ? '' : selection.tests ? `${spec.name}: ${spec.count} input combinations` : plan(spec);
    const types = describeTypes(spec).join('\n');
    const required = spec.observations.map(({ name, type, lo, hi, list }) =>
      `Runtime observation: ${name}: ${type ?? `${lo}..=${hi}`}${list ? '[]' : ''}`);
    if (required.length) required.push('Planning and solver analysis cover return values only.');
    return [summary, types, required.join('\n'), explain(spec, selection)].filter(Boolean).join('\n\n');
  }
  if (command === 'diff' && positionals.length === 3) {
    if (settings.start) throw Error('diff compares single calls. Use plan to compare sequences.');
    const after = load(other);
    if (after.laws) throw Error('diff needs two operation contracts');
    if (spec.observations.length || after.observations.length) {
      throw Error('diff cannot compare runtime observations');
    }
    return diff(spec, after) + coverageChange(spec, after, settings);
  }
  throw Error(usage);
}

try {
  console.log(main());
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
