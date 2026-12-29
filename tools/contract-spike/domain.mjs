import { parseSpecification } from './syntax.mjs';
import { checkTotality, symbolicChanges } from './solver.mjs';
import { sameUnit } from './types.mjs';

const operations = {
  '+': (a, b) => a + b, '-': (a, b) => a - b,
  '<': (a, b) => a < b, '<=': (a, b) => a <= b,
  '>': (a, b) => a > b, '>=': (a, b) => a >= b,
  '==': (a, b) => a === b, '!=': (a, b) => a !== b,
  '&&': (a, b) => a && b, '||': (a, b) => a || b,
};

export function evaluate(expr, values) {
  if (typeof expr === 'number') return expr;
  if (typeof expr === 'string') return values[expr];
  const [op, left, right] = expr;
  return operations[op](evaluate(left, values), evaluate(right, values));
}

export function* comparisons(expr) {
  const [op, left, right] = expr;
  if (op === '&&' || op === '||') {
    yield* comparisons(left);
    yield* comparisons(right);
  } else yield expr;
}

// A comparison with n can change only at n or n + 1. This works for
// both a threshold on one input and a bound on the returned value.
function partition({ lo, hi }, thresholds, check) {
  const cuts = new Set([lo, hi + 1]);
  for (const n of thresholds) {
    if (lo < n && n <= hi) cuts.add(n);
    if (lo <= n && n < hi) cuts.add(n + 1);
  }
  const bands = [];
  const sorted = [...cuts].sort((a, b) => a - b);
  for (let i = 0; i < sorted.length - 1; i++) {
    const value = check(sorted[i]);
    const end = sorted[i + 1] - 1;
    if (bands.at(-1)?.value === value) bands.at(-1).hi = end;
    else bands.push({ lo: sorted[i], hi: end, value });
  }
  return bands;
}

const range = (lo, hi) => lo === hi ? `${lo}` : `${lo}..=${hi}`;
export const label = values => Object.entries(values).map(([k, v]) => `${k}=${v}`).join(', ');

function* combinations(inputs, index = 0, values = {}) {
  if (index === inputs.length) {
    yield values;
    return;
  }
  const { name, lo, hi } = inputs[index];
  for (let x = lo; x <= hi; x++) {
    yield* combinations(inputs, index + 1, { ...values, [name]: x });
  }
}

export function allowedAt({ expression, result, output }, values) {
  if (!result) return evaluate(expression, values);
  const thresholds = [...comparisons(expression)]
    .filter(([, left]) => left === output).map(test => evaluate(test[2], values));
  const allowed = partition(result, thresholds,
    x => evaluate(expression, { ...values, [output]: x })).filter(b => b.value);
  if (!allowed.length) throw Error(`No permitted ${output} for ${label(values)}`);
  return allowed.map(({ lo, hi }) => range(lo, hi)).join(' or ');
}

export function parse(text, readTypes) {
  const spec = parseSpecification(text, readTypes);
  if (spec.laws) return spec;
  const { inputs, result, expression } = spec;
  spec.count = inputs.reduce((total, { lo, hi }) => total * BigInt(hi - lo + 1), 1n);
  const tests = [...comparisons(expression)];
  if (!result && inputs.length === 1 && tests.every(([, a, b]) =>
    a === inputs[0].name && typeof b === 'number')) {
    const [input] = inputs;
    const bands = partition(input, tests.map(test => test[2]),
      x => evaluate(expression, { [input.name]: x }));
    return { ...spec, bands };
  }

  if (spec.count > 10000n) {
    if (result) checkTotality(spec);
    return { ...spec, symbolic: true };
  }
  if (inputs.length === 1) {
    const [input] = inputs;
    const points = Array.from({ length: Number(spec.count) }, (_, i) => input.lo + i);
    return { ...spec, bands: partition(input, points, x => allowedAt(spec, { [input.name]: x })) };
  }
  const rows = new Map();
  for (const values of combinations(inputs)) rows.set(label(values), allowedAt(spec, values));
  return { ...spec, rows };
}

export function plan({ name, inputs, output, rows, bands, symbolic, count, result }) {
  if (symbolic || rows?.size > 32 || bands?.length > 32) {
    const method = symbolic ? 'Z3' : 'Enumeration';
    return `${name}: ${count} input combinations\n` + (result
      ? `${method}: at least one permitted ${output} for every input combination`
      : `Boolean expression: one ${output} for every input combination`);
  }
  if (rows) {
    return [
      `${name}: ${rows.size} input combinations`,
      ...Array.from(rows, ([key, value]) => `${key}: ${output} ${value}`),
    ].join('\n');
  }
  const [input] = inputs;
  return [
    `${name}: ${input.hi - input.lo + 1} inputs`,
    ...bands.map(({ lo, hi, value }) => `${input.name} ${range(lo, hi)}: ${output} ${value}`),
  ].join('\n');
}

export function diff(before, after) {
  const { name, inputs, output } = before;
  if (name !== after.name || output !== after.output || !!before.result !== !!after.result ||
      inputs.length !== after.inputs.length || inputs.some((x, i) => x.name !== after.inputs[i].name)) {
    throw Error('Compare the same contract, inputs and result');
  }
  inputs.forEach((x, i) => sameUnit(x.name, x.unit, after.inputs[i].unit));
  if (before.result) sameUnit(output, before.result.unit, after.result.unit);
  const changes = [];
  function record(key, old = 'outside', next = 'outside') {
    if (old !== next) changes.push(`${name}: ${key}: ${output} ${old} -> ${next}`);
  }
  if (before.symbolic || after.symbolic) {
    changes.push(...symbolicChanges(before, after));
  } else if (inputs.length === 1) {
    const a = before.bands;
    const b = after.bands;
    const cuts = new Set([...a, ...b].flatMap(({ lo, hi }) => [lo, hi + 1]));
    const sorted = [...cuts].sort((x, y) => x - y);
    let i = 0;
    let j = 0;
    for (const [index, lo] of sorted.slice(0, -1).entries()) {
      while (a[i]?.hi < lo) i++;
      while (b[j]?.hi < lo) j++;
      record(`${inputs[0].name} ${range(lo, sorted[index + 1] - 1)}`,
        a[i]?.lo <= lo ? String(a[i].value) : undefined,
        b[j]?.lo <= lo ? String(b[j].value) : undefined);
    }
  } else {
    const keys = new Set([...before.rows.keys(), ...after.rows.keys()]);
    for (const key of keys) record(key, before.rows.get(key), after.rows.get(key));
  }
  return changes.join('\n') || `${name}: no change`;
}
