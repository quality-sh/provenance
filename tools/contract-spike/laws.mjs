import { sameUnit } from './types.mjs';

export function parseLaws({ identifier, take, accept, peek }, range) {
  const name = identifier();
  take('{');
  const fields = new Map();
  while (accept('state')) {
    const key = identifier();
    if (fields.has(key)) throw Error(`Duplicate state: ${key}`);
    const domain = range();
    const list = accept('[');
    if (list) take(']');
    fields.set(key, { name: key, ...domain, list });
  }
  function term() {
    const key = identifier();
    const field = fields.get(key);
    if (!field) throw Error(`Unknown state: ${key}`);
    if (!field.list) return { key, unit: field.unit };
    take('.');
    const op = take(/^(sum|count)$/, 'sum or count');
    return { key: `${key}.${op}`, unit: op === 'sum' ? field.unit : undefined };
  }
  const laws = [];
  do {
    take('conserve');
    const first = term();
    const keys = [first.key];
    while (accept('+')) {
      const next = term();
      sameUnit('conserve', first.unit, next.unit);
      keys.push(next.key);
    }
    laws.push({ keys, unit: first.unit });
  } while (peek() === 'conserve');
  take('}');
  if (peek()) throw Error(`Unexpected token: ${peek()}`);
  return { name, fields: [...fields.values()], laws };
}

export function planLaws({ name, fields, laws }) {
  const lines = [`${name}: check each pair of consecutive observed states`];
  for (const field of fields) {
    lines.push(`  ${field.name}: ${field.type ?? `${field.lo}..=${field.hi}`}${field.list ? '[]' : ''}`);
  }
  for (const { keys } of laws) {
    const total = side => keys.map(key => `${side}.${key}`).join(' + ');
    lines.push(`  ${total('before')} == ${total('after')}`);
  }
  return lines.join('\n');
}

// This function also runs in the generated test. Evaluate each state
// before requesting the next one, since a projection can reuse storage.
export function checkHistory({ name, fields, laws }, history) {
  function measure(state, index) {
    const values = new Map();
    for (const field of fields) {
      const key = field.name;
      const value = state && Object.hasOwn(state, key) ? state[key] : undefined;
      if (value == null) throw Error(`inconclusive: state ${index} lacks ${key}`);
      const valid = x => Number.isInteger(x) && x >= field.lo && x <= field.hi;
      if (field.list ? !Array.isArray(value) || !Array.from(value).every(valid) : !valid(value)) {
        throw Error(`state ${index}: ${key} violates ${field.type ?? `${field.lo}..=${field.hi}`}${field.list ? '[]' : ''}`);
      }
      if (field.list) {
        values.set(`${key}.sum`, value.reduce((total, x) => total + BigInt(x), 0n));
        values.set(`${key}.count`, BigInt(value.length));
      } else values.set(key, BigInt(value));
    }
    return laws.map(({ keys }) => keys.reduce((sum, key) => sum + values.get(key), 0n));
  }

  let before;
  let states = 0;
  for (const state of history) {
    const after = measure(state, states);
    if (before) {
      for (const [i, { keys, unit }] of laws.entries()) {
        const delta = after[i] - before[i];
        if (delta === 0n) continue;
        throw Error(`${name}, transition ${states}: ${keys.join(' + ')}: ` +
          `${before[i]} -> ${after[i]}${unit ? ` ${unit}` : ''} (delta ${delta > 0n ? '+' : ''}${delta})`);
      }
    }
    before = after;
    states++;
  }
  if (states < 2) throw Error('inconclusive: supply at least two states');
  return `${name}: ${states - 1} observed transition${states === 2 ? '' : 's'} passed`;
}

export function compileLaws(spec, binding) {
  if (!/^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/.test(binding)) throw Error('Use --bind module:history');
  const [module, symbol] = binding.split(':');
  return `import test from 'node:test';
import { ${symbol} as history } from './${module}.mjs';

${checkHistory.toString()}

test('${spec.name}: ${binding}', t => {
  t.diagnostic(checkHistory(${JSON.stringify(spec)}, history()));
});`;
}
