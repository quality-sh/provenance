import { readFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { diff, parse, plan } from './domain.mjs';
import { compile } from './targets.mjs';

const usage = `node contract.mjs plan FILE
node contract.mjs diff BEFORE AFTER
node contract.mjs compile FILE --target node-test|rust-test|blood-test|z3 --bind module:function`;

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
    options: { target: { type: 'string' }, bind: { type: 'string' }, help: { type: 'boolean' } },
  });
  const [command, file, other] = positionals;
  if (values.help) return usage;
  if (command === 'compile' && positionals.length === 2) {
    return compile(load(file), values.target, values.bind);
  }
  if (Object.keys(values).length) throw Error(usage);
  if (command === 'plan' && positionals.length === 2) return plan(load(file));
  if (command === 'diff' && positionals.length === 3) return diff(load(file), load(other));
  throw Error(usage);
}

try {
  console.log(main());
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
