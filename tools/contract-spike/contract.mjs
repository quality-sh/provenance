import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { diff, parse, plan } from './domain.mjs';
import { compile } from './targets.mjs';
import { coverageChange, explain, policy, select } from './planner.mjs';
import { stateInput } from './sequences.mjs';
import { describeTypes } from './types.mjs';

const usage = `node contract.mjs plan FILE
node contract.mjs diff BEFORE AFTER
node contract.mjs compile FILE --target node-test|rust-test|blood-test|z3 --bind module:function

Native verification options for plan, diff and compile:
  --mode auto|exhaustion|examples|property|scenarios  --budget CALLS (default 256)
  --time-ms MILLISECONDS --case-us MICROSECONDS  --seed INTEGER (default 1)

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
      mode: { type: 'string' }, seed: { type: 'string' }, budget: { type: 'string' },
      'time-ms': { type: 'string' }, 'case-us': { type: 'string' },
      start: { type: 'string' }, steps: { type: 'string' }, factory: { type: 'boolean' },
    },
  });
  const [command, file, other] = positionals;
  if (values.help) return usage;
  const { target, bind, factory, ...options } = values;
  if (factory && (!options.start || !['node-test', 'rust-test'].includes(target))) {
    throw Error('--factory requires a Node or Rust sequence test');
  }
  if (command === 'compile' && positionals.length === 2 && target && bind) {
    if (target === 'z3' && Object.keys(options).some(key => !['start', 'steps'].includes(key))) {
      throw Error('Native test options do not apply to Z3');
    }
    const spec = load(file);
    const settings = policy(options);
    if (target === 'z3') {
      const sequence = settings.start && { ...stateInput(spec, settings.start), steps: settings.steps };
      return compile(spec, target, bind, { sequence });
    }
    return compile(spec, target, bind, select(spec, settings), factory);
  }
  if (target || bind) throw Error(usage);
  const settings = policy(options);
  if (command === 'plan' && positionals.length === 2) {
    const spec = load(file);
    const selection = select(spec, settings);
    const summary = selection.sequence ? '' : selection.tests ? `${spec.name}: ${spec.count} input combinations` : plan(spec);
    const types = describeTypes(spec).join('\n');
    return [summary, types, explain(spec, selection)].filter(Boolean).join('\n\n');
  }
  if (command === 'diff' && positionals.length === 3) {
    if (settings.start) throw Error('diff compares single calls. Use plan to compare sequences.');
    const before = load(file);
    const after = load(other);
    return diff(before, after) + coverageChange(before, after, settings);
  }
  throw Error(usage);
}

try {
  console.log(main());
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
