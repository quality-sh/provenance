import { instrument } from './observer.mjs';

const smtOperators = { '==': '=', '!=': 'distinct', '&&': 'and', '||': 'or' };

export function render(expr, names, target) {
  if (typeof expr === 'number') {
    if (target === 'z3' && expr < 0) return `(- ${-expr})`;
    if (target === 'rust-test') return `${expr}i64`;
    if (target === 'blood-test') return `(${expr}i64)`;
    return String(expr);
  }
  if (typeof expr === 'string') return names.get(expr) ?? expr;
  const [op, left, right] = expr;
  const a = render(left, names, target);
  const b = render(right, names, target);
  if (target === 'z3') return `(${smtOperators[op] ?? op} ${a} ${b})`;
  return `(${a} ${op} ${b})`;
}

export function conditions({ output, result, expression, clauses }) {
  if (!result) return [['==', output, expression]];
  // Result bounds are obligations, never assumptions on the subject.
  const inRange = ['&&', ['>=', output, result.lo], ['<=', output, result.hi]];
  return [inRange, ...clauses];
}

function z3(spec, module, symbol, sequence) {
  const { inputs, name, output } = spec;
  const lines = [
    `; ${name}: find a violation of the contract for ${output}.`,
    `(include "${module}.smt2")`,
  ];
  const checks = [];
  let previous = sequence && render(sequence.initial, new Map(), 'z3');
  for (let i = 1; i <= (sequence?.steps ?? 1); i++) {
    const names = new Map();
    for (const { name, lo, hi } of inputs) {
      // Constrain only commands. A bad return must remain visible even if
      // it puts the next call outside the declared state domain.
      if (name === sequence?.name) {
        names.set(name, previous);
        continue;
      }
      const variable = sequence ? `contract_${i}_${name}` : `contract_${name}`;
      if (variable === symbol) throw Error('The input and function names conflict');
      names.set(name, variable);
      lines.push(`(declare-const ${variable} Int)`);
      const bounds = ['&&', ['>=', name, lo], ['<=', name, hi]];
      lines.push(`(assert ${render(bounds, names, 'z3')})`);
    }
    const call = `(${symbol} ${[...names.values()].join(' ')})`;
    previous = sequence ? `contract.return.${i}` : 'contract.return';
    names.set(output, previous);
    lines.push(`(define-fun ${previous} () ${spec.result ? 'Int' : 'Bool'} ${call})`);
    checks.push(...conditions(spec).map(expr => render(expr, names, 'z3')));
  }
  lines.push(`(assert (not (and\n  ${checks.join('\n  ')})))`, '(check-sat)');
  return lines.join('\n');
}

function indent(text) {
  return text.split('\n').map(line => `    ${line}`).join('\n');
}

function assertions(spec, target, args, sequence = false) {
  const { inputs, output, result } = spec;
  const node = target === 'node-test';
  const rust = target === 'rust-test';
  const widen = x => node ? x : rust ? `i64::from(${x})` : `${x}.to_i64()`;
  const names = new Map(inputs.map((input, i) => [input.name, widen(args[i])]));
  names.set(output, result ? widen('actual') : 'actual');
  const show = x => node ? `\${${x}}` : rust ? '{}' : `$${x}`;
  const point = inputs.map((v, i) => `${v.name}=${show(args[i])}`).join(', ');
  const prefix = sequence ? `step ${show('step')}: ` : '';
  const diagnostic = `${prefix}${point}: ${output}=${show('actual')}`;
  const fields = sequence ? ['step', ...args] : args;
  if (node && !result) {
    return `const expected = ${render(spec.expression, names, target)};
assert.equal(actual, expected, \`${point}: expected ${output}=\${expected}, got \${actual}\`);`;
  }
  const lines = [];
  if (node) lines.push(`assert.ok(Number.isInteger(actual), \`${diagnostic}: expected an integer\`);`);
  for (const [index, expr] of conditions(spec).entries()) {
    const check = render(expr, names, target);
    const type = index === 0 && result?.type ? `${result.type} ` : '';
    const message = `${diagnostic} violates ${type}${render(expr, new Map(), 'text')}`;
    if (node) lines.push(`assert.ok(${check}, \`${message}\`);`);
    else if (rust) lines.push(`assert!(${check}, "${message}", ${fields.join(', ')}, actual);`);
    else lines.push(`std.test.assert_eq("${message}", ${check}, true)`);
  }
  return lines.join('\n');
}

function observerSource(spec, binding, observer, selection, args) {
  const [module, symbol] = observer.split(':');
  const inputs = spec.inputs.map(x => x.name);
  const meta = { contract: spec.name, subject: binding, observer, method: selection.method,
    inputs, output: spec.output };
  const fields = spec.observations.map(({ clauses, ...field }) => {
    const keys = [field.name, `${field.name}.count`, `${field.name}.sum`, ...inputs, spec.output];
    const names = new Map(keys.map(key => [key, `values["${key}"]`]));
    const checks = clauses.map(expr => {
      const needsResult = expr.flat(Infinity).includes(spec.output);
      return `["${render(expr, new Map(), 'text')}", ${needsResult}, values => ${render(expr, names, 'node-test')}]`;
    });
    return `{ ...${JSON.stringify(field)}, checks: [${checks.join(', ')}] }`;
  });
  return `import { appendFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { ${symbol} as watch } from './${module}.mjs';

${instrument.toString()}

function verifyResult(step, ${args.join(', ')}, actual) {
${indent(assertions(spec, 'node-test', args, !!selection.sequence))}
}

const observe = instrument(${JSON.stringify(meta)}, watch, verifyResult, [
${indent(fields.join(',\n'))}
], appendFileSync, randomUUID());`;
}

function sequenceBody(spec, target, subject, helper, sequence, rows, factory) {
  const node = target === 'node-test';
  const rust = target === 'rust-test';
  const end = node || rust ? ';' : '';
  const lines = [];
  if (factory) {
    lines.push(`${node ? 'const' : 'let mut'} apply = ${subject}(${sequence.initial});`);
  }
  let previous = sequence.initial;
  for (const [i, row] of rows.entries()) {
    let k = 0;
    const inputs = spec.inputs.map(x => x.name === sequence.name ? previous : row[k++]);
    const call = factory ? `apply(${row.join(', ')})` : `${subject}(${inputs.join(', ')})`;
    const next = `state${i + 1}`;
    const binding = node ? `const ${next}` : `let ${next}: i32`;
    if (spec.observations.length) {
      lines.push(`${binding} = observe(() => ${call}, [${inputs.join(', ')}], ${i + 1});`);
    } else {
      lines.push(`${binding} = ${call}${end}`);
      lines.push(`${helper}(${i + 1}, ${inputs.join(', ')}, ${next})${end}`);
    }
    previous = next;
  }
  return lines.join('\n');
}

function testSource(spec, module, symbol, target, selection, factory, observer) {
  const { cases, tests, sequence, sequences } = selection;
  const { inputs, name, output, result } = spec;
  const node = target === 'node-test';
  const rust = target === 'rust-test';
  const args = inputs.map((_, i) => `x${i}`);
  const type = result ? 'i32' : 'bool';
  const subject = node ? 'subject' : rust ? `subject::${symbol}` : `${module}.${symbol}`;
  const call = `${subject}(${args.join(', ')})`;
  const invoke = node ? `const actual = ${call};` : `let actual: ${type} = ${call}${rust ? ';' : ''}`;
  let body = sequence ? assertions(spec, target, args, true) : `${invoke}\n${assertions(spec, target, args)}`;
  let header = node ? `import assert from 'node:assert/strict';
import test from 'node:test';
import { ${symbol} as subject } from './${module}.mjs';`
    : rust ? `#[path = "${module}.rs"]\nmod subject;` : `namespace ${module}`;
  if (observer) {
    header += '\n' + observerSource(spec, `${module}:${symbol}`, observer, selection, args);
    body = `observe(() => ${call}, [${args.join(', ')}]);`;
  }
  const test = (id, code) => node ? `test('${id}', () => {\n${indent(code)}\n});`
    : rust ? `#[test]\nfn ${id}() {\n${indent(code)}\n}`
    : `test "${id}" {\n${indent(code)}\n}`;
  if (sequence || tests || (cases && !node && !rust)) {
    const helper = `check_${name}_${sequence ? 'step' : 'case'}`;
    const fields = sequence ? ['step', ...args, 'actual'] : args;
    const params = fields.map(x => node ? x : `${x}: i32`).join(', ');
    const signature = node ? `function ${helper}(${params})` : rust ? `fn ${helper}(${params})`
      : `priv fn ${helper}(${params}) needs { std.test.Asserts }`;
    const definition = `${signature} {\n${indent(body)}\n}`;
    if (sequence) {
      const checks = sequences.map((rows, i) => test(`${name}_sequence_${i + 1}`,
        sequenceBody(spec, target, subject, helper, sequence, rows, factory)));
      return [header, observer ? '' : definition, ...checks].filter(Boolean).join('\n\n');
    }
    const check = row => `${helper}(${row.join(', ')})${node || rust ? ';' : ''}`;
    const checks = tests
      ? tests.map(t => `// ${t.description.replaceAll('\n', '\n// ')}\n${test(t.name, check(t.row))}`)
      : [test(`contract ${name}`, cases.map(check).join('\n'))];
    return [header, definition, ...checks].join('\n\n');
  }
  if (cases) {
    const data = cases.map(row => `    [${row.join(', ')}],`).join('\n');
    const pattern = `[${args.join(', ')}]`;
    const head = node ? `for (const ${pattern} of` : `for ${pattern} in`;
    body = `${head} [\n${data}\n]${node ? ')' : ''} {\n${indent(body)}\n}`;
  }
  for (let i = inputs.length - 1; !cases && i >= 0; i--) {
    const { lo, hi } = inputs[i];
    const x = args[i];
    if (node) body = `for (let ${x} = ${lo}; ${x} <= ${hi}; ${x}++) {\n${indent(body)}\n}`;
    else if (rust) body = `for ${x} in ${lo}i32..=${hi}i32 {\n${indent(body)}\n}`;
    else body = `loop (${x}: i32 = ${lo}) {
${indent(body)}
    if ${x} == ${hi} { break }
    continue(${x} + 1)
}`;
  }
  const id = node ? `${name}: ${output}` : rust ? `contract_${name}` : `contract ${name}`;
  return `${header}\n\n${test(id, body)}`;
}

export function compile(contract, target, binding, selection, factory, observer) {
  if (!/^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/.test(binding)) {
    throw Error('Use --bind module:function with lower-case names');
  }
  const [module, symbol] = binding.split(':');
  if (target === 'z3') return z3(contract, module, symbol, selection.sequence);
  if (['node-test', 'rust-test', 'blood-test'].includes(target)) {
    const { method, calls, seed } = selection;
    const note = method === 'property' ? `; seed ${seed}` : '';
    const coverage = selection.coverage ?? `${calls} of ${contract.count} inputs${note}`;
    return `// ${method}: ${coverage}\n` +
      testSource(contract, module, symbol, target, selection, factory, observer);
  }
  throw Error('Select --target node-test, rust-test, blood-test or z3');
}
