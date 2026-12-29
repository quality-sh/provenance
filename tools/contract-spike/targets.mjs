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

export function conditions({ output, result, expression }) {
  if (!result) return [['==', output, expression]];
  // Result bounds are obligations, never assumptions on the subject.
  const inRange = ['&&', ['>=', output, result.lo], ['<=', output, result.hi]];
  function split(expr) {
    if (expr[0] !== '&&') return [expr];
    return [...split(expr[1]), ...split(expr[2])];
  }
  return [inRange, ...split(expression)];
}

function z3(spec, module, symbol) {
  const { inputs, name, output } = spec;
  const names = new Map(inputs.map(x => [x.name, `contract_${x.name}`]));
  if ([...names.values()].includes(symbol)) throw Error('The input and function names conflict');
  const lines = [
    `; ${name}: find an input where the model violates the contract for ${output}.`,
    `(include "${module}.smt2")`,
  ];
  for (const { name, lo, hi } of inputs) {
    lines.push(`(declare-const ${names.get(name)} Int)`);
    const bounds = ['&&', ['>=', name, lo], ['<=', name, hi]];
    lines.push(`(assert ${render(bounds, names, 'z3')})`);
  }
  const call = `(${symbol} ${[...names.values()].join(' ')})`;
  names.set(output, 'contract.return');
  const checks = conditions(spec).map(expr => render(expr, names, 'z3'));
  lines.push(`(define-fun contract.return () ${spec.result ? 'Int' : 'Bool'} ${call})`,
    `(assert (not (and\n  ${checks.join('\n  ')})))`, '(check-sat)');
  return lines.join('\n');
}

function indent(text) {
  return text.split('\n').map(line => `    ${line}`).join('\n');
}

function assertions(spec, target, args) {
  const { inputs, name, output, result } = spec;
  const node = target === 'node-test';
  const rust = target === 'rust-test';
  const widen = x => node ? x : rust ? `i64::from(${x})` : `${x}.to_i64()`;
  const names = new Map(inputs.map((input, i) => [input.name, widen(args[i])]));
  names.set(output, result ? widen('actual') : 'actual');
  const show = x => node ? `\${${x}}` : rust ? '{}' : `$${x}`;
  const point = inputs.map((v, i) => `${v.name}=${show(args[i])}`).join(', ');
  const diagnostic = `${point}: ${output}=${show('actual')}`;
  if (node && !result) {
    return `const expected = ${render(spec.expression, names, target)};
assert.equal(actual, expected, \`${point}: expected ${output}=\${expected}, got \${actual}\`);`;
  }
  const lines = [];
  if (node) lines.push(`assert.ok(Number.isInteger(actual), \`${diagnostic}: expected an integer\`);`);
  for (const expr of conditions(spec)) {
    const check = render(expr, names, target);
    const message = `${diagnostic} violates ${render(expr, new Map(), 'text')}`;
    if (node) lines.push(`assert.ok(${check}, \`${message}\`);`);
    else if (rust) lines.push(`assert!(${check}, "${message}", ${args.join(', ')}, actual);`);
    else lines.push(`std.test.assert_eq("${message}", ${check}, true)`);
  }
  return lines.join('\n');
}

function testSource(spec, module, symbol, target, cases) {
  const { inputs, name, output, result } = spec;
  const node = target === 'node-test';
  const rust = target === 'rust-test';
  const args = inputs.map((_, i) => `x${i}`);
  const type = result ? 'i32' : 'bool';
  const call = `(${args.join(', ')})`;
  const invoke = node ? `const actual = subject${call};`
    : rust ? `let actual: ${type} = subject::${symbol}${call};`
    : `let actual: ${type} = ${module}.${symbol}${call}`;
  let body = `${invoke}\n${assertions(spec, target, args)}`;
  if (cases) {
    if (!node && !rust) {
      const helper = `check_${name}_case`;
      const params = args.map(x => `${x}: i32`).join(', ');
      return `namespace ${module}

priv fn ${helper}(${params}) needs { std.test.Asserts } {
${indent(body)}
}

test "contract ${name}" {
${cases.map(row => `    ${helper}(${row.join(', ')})`).join('\n')}
}`;
    }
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
  if (node) return `import assert from 'node:assert/strict';
import test from 'node:test';
import { ${symbol} as subject } from './${module}.mjs';

test('${name}: ${output}', () => {
${indent(body)}
});`;
  if (rust) return `#[path = "${module}.rs"]
mod subject;

#[test]
fn contract_${name}() {
${indent(body)}
}`;
  return `namespace ${module}

test "contract ${name}" {
${indent(body)}
}`;
}

export function compile(contract, target, binding, selection) {
  if (!/^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/.test(binding)) {
    throw Error('Use --bind module:function with lower-case names');
  }
  const [module, symbol] = binding.split(':');
  if (target === 'z3') return z3(contract, module, symbol);
  if (['node-test', 'rust-test', 'blood-test'].includes(target)) {
    const { method, calls, seed, cases } = selection;
    const note = method === 'property' ? `; seed ${seed}` : '';
    return `// ${method}: ${calls} of ${contract.count} inputs${note}\n` +
      testSource(contract, module, symbol, target, cases);
  }
  throw Error('Select --target node-test, rust-test, blood-test or z3');
}
