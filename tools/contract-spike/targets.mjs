function nodeTest({ name, input, output, bands }, module, symbol) {
  const rows = bands.map(b => `    [${b.lo}, ${b.hi}, ${b.value}],`);
  return `import assert from 'node:assert/strict';
import test from 'node:test';
import { ${symbol} as subject } from './${module}.mjs';

test('${name}: ${output}', () => {
  for (const [lo, hi, expected] of [
${rows.join('\n')}
  ]) {
    for (let x = lo; x <= hi; x++) {
      const actual = subject(x);
      assert.equal(actual, expected, \`${input}=\${x}: expected ${output}=\${expected}, got \${actual}\`);
    }
  }
});`;
}

function rustTest({ name, input, output, bands }, module, symbol) {
  const rows = bands.map(b => `        (${b.lo}..=${b.hi}, ${b.value}),`);
  return `#[path = "${module}.rs"]
mod subject;

#[test]
fn contract_${name}() {
    for (inputs, expected) in [
${rows.join('\n')}
    ] {
        for x in inputs {
            let actual: bool = subject::${symbol}(x);
            assert_eq!(actual, expected, "${input}={x}: ${output}");
        }
    }
}`;
}

function bloodTest({ name, input, output, bands }, module, symbol) {
  const checks = bands.map(({ lo, hi, value }) => `    loop (x: i32 = ${lo}) {
        std.test.assert_eq("${input}=$x: ${output}", ${symbol}(x), ${value})
        if x == ${hi} { break }
        continue(x + 1)
    }`);
  return `namespace ${module}

test "contract ${name}" {
${checks.join('\n')}
}`;
}

const int = n => n < 0 ? `(- ${-n})` : `${n}`;

function z3({ name, input, output, bands }, module, symbol) {
  const x = `contract_${input}`;
  if (x === symbol) throw Error('The model function and the input symbol have the same name');
  const between = (lo, hi) => `(and (<= ${int(lo)} ${x}) (<= ${x} ${int(hi)}))`;
  const yes = bands.filter(b => b.value).map(b => between(b.lo, b.hi));
  const expected = yes.length > 1 ? `(or ${yes.join(' ')})` : yes[0] ?? 'false';
  return `; ${name}: find an input where the model disagrees about ${output}.
(include "${module}.smt2")
(declare-const ${x} Int)
(assert ${between(bands[0].lo, bands.at(-1).hi)})
(assert (distinct (${symbol} ${x}) ${expected}))
(check-sat)`;
}

const targets = new Map([
  ['node-test', nodeTest], ['rust-test', rustTest], ['blood-test', bloodTest], ['z3', z3],
]);

export function compile(contract, target, binding) {
  const emit = targets.get(target);
  if (!emit) throw Error(`Select --target ${[...targets.keys()].join(', ')}`);
  if (!/^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/.test(binding)) {
    throw Error('Use --bind module:function with lower-case names');
  }
  return emit(contract, ...binding.split(':'));
}
