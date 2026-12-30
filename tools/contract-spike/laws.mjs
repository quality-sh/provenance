import { render } from './targets.mjs';

export function planLaws({ name, fields, facts, laws }) {
  const lines = [`${name}: check each pair of consecutive observed states`];
  const types = new Map();
  for (const { identity, index } of [...facts, ...fields]) {
    const entity = identity ?? index;
    if (entity) types.set(entity.type, entity.ids);
  }
  for (const [type, ids] of types) lines.push(`  ${type}: ${ids.join(', ')}`);
  const type = field => field.identity?.type ?? field.type ?? `${field.lo}..=${field.hi}`;
  for (const fact of facts) lines.push(`  fixed ${fact.name}: ${type(fact)}`);
  for (const field of fields) {
    const suffix = field.index ? `[${field.index.type}]` : field.list ? '[]' : '';
    lines.push(`  ${field.name}: ${type(field)}${suffix}`);
  }
  for (const { keys, label, text, expr } of laws) {
    if (keys) {
      const total = side => keys.map(key => `${side}.${key}`).join(' + ');
      lines.push(`  ${total('before')} == ${total('after')}`);
    } else lines.push(`  ${label}: ${text ?? render(expr, new Map(), 'text')}`);
  }
  return lines.join('\n');
}

// This function also runs in the generated test. Read each state before
// requesting the next one, since a projection can reuse storage.
export function checkHistory({ name, fields, facts, laws }, history) {
  function required(record, key, context) {
    if (record == null || !Object.hasOwn(record, key) || record[key] == null) {
      throw Error(`inconclusive: ${context} lacks ${key}`);
    }
    return record[key];
  }
  function scalar(field, value, path) {
    if (field.identity) {
      if (!field.identity.ids.includes(value)) throw Error(`${path} violates ${field.identity.type}`);
      return value;
    }
    if (!Number.isInteger(value) || value < field.lo || value > field.hi) {
      throw Error(`${path} violates ${field.type ?? `${field.lo}..=${field.hi}`}`);
    }
    return BigInt(value);
  }
  const fixed = new Map();
  for (const fact of facts) {
    const value = required(history?.facts, fact.name, 'history');
    fixed.set(fact.name, scalar(fact, value, fact.name));
  }
  function measure(state, index) {
    const values = new Map();
    for (const field of fields) {
      const key = field.name;
      const value = required(state, key, `state ${index}`);
      const path = `state ${index}: ${key}`;
      if (!field.list && !field.index) {
        values.set(key, scalar(field, value, path));
        continue;
      }
      let items;
      if (field.index) {
        if (typeof value !== 'object' || Array.isArray(value)) throw Error(`${path} needs ${field.index.type} keys`);
        for (const id of Object.keys(value)) {
          if (!field.index.ids.includes(id)) throw Error(`${path}.${id} is outside ${field.index.type}`);
        }
        const byId = new Map();
        for (const id of field.index.ids) {
          const item = required(value, id, path);
          byId.set(id, scalar(field, item, `${path}.${id}`));
          const identity = `${field.index.type}.${id}`;
          fixed.set(identity, id);
          values.set(`${key}[${identity}]`, byId.get(id));
        }
        for (const fact of facts) {
          if (fact.identity?.type === field.index.type) {
            values.set(`${key}[${fact.name}]`, byId.get(fixed.get(fact.name)));
          }
        }
        items = [...byId.values()];
      } else {
        if (!Array.isArray(value)) throw Error(`${path} needs a list`);
        items = Array.from(value, x => scalar(field, x, path));
      }
      values.set(`${key}.sum`, items.reduce((total, x) => total + x, 0n));
      values.set(`${key}.count`, BigInt(items.length));
    }
    return values;
  }

  function evaluate(expr, before, after) {
    if (typeof expr === 'number') return BigInt(expr);
    if (typeof expr === 'string') {
      if (fixed.has(expr)) return fixed.get(expr);
      const side = expr.startsWith('before.') ? before : after;
      return side.get(expr.slice(expr.indexOf('.') + 1));
    }
    const [op, left, right] = expr;
    const a = evaluate(left, before, after);
    const b = evaluate(right, before, after);
    switch (op) {
      case '+': return a + b;
      case '-': return a - b;
      case '&&': return a && b;
      case '||': return a || b;
      case '==': return a === b;
      case '!=': return a !== b;
      case '<': return a < b;
      case '<=': return a <= b;
      case '>': return a > b;
      case '>=': return a >= b;
      default: throw Error(`Unknown operator: ${op}`);
    }
  }

  const sequence = facts.length ? history.states : history;
  if (!sequence?.[Symbol.iterator]) throw Error('inconclusive: supply a sequence of states');
  let before;
  let states = 0;
  for (const state of sequence) {
    const after = measure(state, states);
    if (before) {
      for (const { keys, unit, label, expr } of laws) {
        if (evaluate(expr, before, after)) continue;
        const prefix = `${name}, transition ${states}: `;
        if (label) throw Error(`${prefix}${label} failed`);
        const start = evaluate(expr[1], before, after);
        const end = evaluate(expr[2], before, after);
        const delta = end - start;
        throw Error(`${prefix}${keys.join(' + ')}: ` +
          `${start} -> ${end}${unit ? ` ${unit}` : ''} (delta ${delta > 0n ? '+' : ''}${delta})`);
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
