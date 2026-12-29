import { spawnSync } from 'node:child_process';
import { conditions, render } from './targets.mjs';

// Only compiler-generated symbols and terms enter the solver. No subject
// definition or model file is involved in contract analysis.
export function symbols(spec, prefix = '') {
  const names = new Map(spec.inputs.map(({ name }, i) => [name, `${prefix}i${i}`]));
  names.set(spec.output, `${prefix}out`);
  return names;
}

export function domain(spec, names) {
  const terms = spec.inputs.map(({ name, lo, hi }) =>
    render(['&&', ['>=', name, lo], ['<=', name, hi]], names, 'z3'));
  return `(and ${terms.join(' ')})`;
}

export function allows(spec, names) {
  return `(and ${conditions(spec).map(expr => render(expr, names, 'z3')).join(' ')})`;
}

function witness(spec, names, query, includeOutput) {
  const variables = spec.inputs.map(x => x.name);
  if (includeOutput) variables.push(spec.output);
  const model = solve(variables.map(name => names.get(name)), query, [],
    spec.result ? null : names.get(spec.output));
  return model && variables.map(name => `${name}=${model.get(names.get(name))}`).join(', ');
}

export function solve(variables, query, minimize = [], boolean = null) {
  const declarations = variables.map(name => `(declare-const ${name} ${name === boolean ? 'Bool' : 'Int'})`);
  const input = [...declarations, `(assert ${query})`,
    ...minimize.map(term => `(minimize ${term})`), '(check-sat)'].join('\n');
  const { error, status, stdout, stderr } = spawnSync('z3', ['-in', '-smt2', '-model'], {
    encoding: 'utf8', input, timeout: 5000,
  });
  if (error?.code === 'ENOENT') throw Error('This contract analysis requires z3 on PATH');
  if (error) throw error;
  if (status !== 0) throw Error(`Z3 error: ${stderr || stdout}`);
  if (stdout.trim() === 'unsat') return null;
  if (!/^sat\s/.test(stdout)) throw Error(`Z3 did not decide this query: ${stdout.trim()}`);
  return new Map(variables.map(name => {
    const value = stdout.match(new RegExp(
      `define-fun ${name} \\(\\) (?:Int|Bool)\\s+(true|false|\\d+|\\(- \\d+\\))\\s*\\)`));
    if (!value) throw Error(`Z3 did not return a value for ${name}`);
    return [name, JSON.parse(value[1].replace(/\(- (\d+)\)/, '-$1'))];
  }));
}

export function checkTotality(spec) {
  const names = symbols(spec);
  const gap = `(not (exists ((out Int)) ${allows(spec, names)}))`;
  const example = witness(spec, names, `(and ${domain(spec, names)} ${gap})`, false);
  if (example) throw Error(`No permitted ${spec.output} for ${example}`);
}

export function symbolicChanges(before, after) {
  const names = symbols(before);
  const changes = [];
  for (const [i, old] of before.inputs.entries()) {
    const next = after.inputs[i];
    if (old.lo !== next.lo || old.hi !== next.hi) {
      changes.push(`${before.name}: scope ${old.name} ${old.lo}..=${old.hi} -> ${next.lo}..=${next.hi}`);
    }
  }
  const shared = `${domain(before, names)} ${domain(after, names)}`;
  const a = allows(before, names);
  const b = allows(after, names);
  for (const [kind, from, to] of [['removed', a, b], ['added', b, a]]) {
    const example = witness(before, names, `(and ${shared} ${from} (not ${to}))`, true);
    if (example) changes.push(`${before.name}: ${kind} outcome (witness): ${example}`);
  }
  return changes;
}
