import { readFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { diff, parse, plan } from './domain.mjs';
import { compile } from './targets.mjs';
import { coverageChange, explain, policy, select } from './planner.mjs';

const usage = `node contract.mjs plan FILE
node contract.mjs diff BEFORE AFTER
node contract.mjs compile FILE --target node-test|rust-test|blood-test|z3 --bind module:function

Native verification options for plan, diff and compile:
  --mode auto|exhaustion|examples|property|scenarios  --budget CALLS (default 256)
  --time-ms MILLISECONDS --case-us MICROSECONDS  --seed INTEGER (default 1)`;

function load(path) {
  try {
    return parse(readFileSync(path, 'utf8'));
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
    },
  });
  const [command, file, other] = positionals;
  if (values.help) return usage;
  const { target, bind, ...options } = values;
  if (command === 'compile' && positionals.length === 2 && target && bind) {
    if (target === 'z3' && Object.keys(options).length) throw Error('Native test options do not apply to Z3');
    const spec = load(file);
    return compile(spec, target, bind, target === 'z3' ? null : select(spec, policy(options)));
  }
  if (target || bind) throw Error(usage);
  const settings = policy(options);
  if (command === 'plan' && positionals.length === 2) {
    const spec = load(file);
    const selection = select(spec, settings);
    const summary = selection.tests ? `${spec.name}: ${spec.count} input combinations` : plan(spec);
    return `${summary}\n\n${explain(spec, selection)}`;
  }
  if (command === 'diff' && positionals.length === 3) {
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
