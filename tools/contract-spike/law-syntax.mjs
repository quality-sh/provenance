import { sameUnit } from './types.mjs';

export function parseLaws({ identifier, take, accept, peek, number }, range, types) {
  const name = identifier();
  take('{');
  const entities = new Map();
  const facts = new Map();
  const fields = new Map();
  const typeName = /^[A-Z][a-zA-Z0-9]*$/;
  while (accept('entity')) {
    const type = take(typeName, 'an entity name');
    if (entities.has(type) || types.has(type)) throw Error(`Duplicate type: ${type}`);
    take('{');
    const ids = [];
    do {
      const id = identifier();
      if (ids.includes(id)) throw Error(`Duplicate ${type} identity: ${id}`);
      ids.push(id);
    } while (!accept('}'));
    entities.set(type, { type, ids });
  }
  while (accept('fact')) {
    const key = identifier();
    if (['before', 'after', 'preserve', 'law', 'conserve'].includes(key) || facts.has(key)) {
      throw Error(`Reserved or duplicate fact: ${key}`);
    }
    facts.set(key, { name: key, ...range(entities) });
  }
  while (accept('state')) {
    const key = identifier();
    if (fields.has(key)) throw Error(`Duplicate state: ${key}`);
    const field = { name: key, ...range() };
    if (accept('[')) {
      if (accept(']')) field.list = true;
      else {
        const type = take(typeName, 'an entity name');
        if (!entities.has(type)) throw Error(`Unknown entity: ${type}`);
        field.index = entities.get(type);
        take(']');
      }
    }
    fields.set(key, field);
  }
  if (!fields.size) throw Error('Expected a state');

  function roleFor(index) {
    const role = identifier();
    if (facts.get(role)?.identity !== index) throw Error(`${role} must identify a ${index.type}`);
    return role;
  }

  function quantity(allowSelection) {
    const key = identifier();
    const field = fields.get(key);
    if (!field) throw Error(`Unknown state: ${key}`);
    const unit = field.unit ?? '';
    if (!field.list && !field.index) return { key, unit };
    if (allowSelection && field.index && accept('[')) {
      const role = roleFor(field.index);
      take(']');
      return { key: `${key}[${role}]`, unit };
    }
    take('.');
    const op = take(/^(sum|count)$/, 'sum or count');
    return { key: `${key}.${op}`, unit: op === 'sum' ? unit : '' };
  }

  function atom() {
    if (peek() === 'before' || peek() === 'after') {
      const side = identifier();
      take('.');
      const { key, unit } = quantity(true);
      return { expr: `${side}.${key}`, unit };
    }
    if (!/^[a-z]/.test(peek() ?? '')) return { expr: number() };
    const key = identifier();
    const fact = facts.get(key);
    if (!fact) throw Error(`Unknown fact: ${key}`);
    return { expr: key, identity: fact.identity, unit: fact.unit ?? '' };
  }

  function combine(left, op, right) {
    if (left.identity || right.identity) {
      if (left.identity !== right.identity || !['==', '!='].includes(op)) {
        const type = x => x.identity?.type ?? 'quantity';
        throw Error(`Cannot use ${op} with ${type(left)} and ${type(right)}. Compare identities of the same type for equality.`);
      }
    } else if (left.unit !== undefined && right.unit !== undefined) {
      sameUnit(op, left.unit, right.unit);
    }
    return { expr: [op, left.expr, right.expr], unit: left.unit ?? right.unit };
  }

  function term() {
    let value = atom();
    while (peek() === '+' || peek() === '-') value = combine(value, take(/^[+-]$/), atom());
    return value;
  }

  function preservation(label) {
    const key = identifier();
    const index = fields.get(key)?.index;
    if (!index) throw Error(`preserve needs a state with entity keys: ${key}`);
    take('except');
    const roles = [roleFor(index)];
    while (!['law', 'conserve', '}'].includes(peek())) roles.push(roleFor(index));
    // Expand the exceptions once for both the solver and the history checker.
    const clauses = index.ids.map(id => {
      const identity = `${index.type}.${id}`;
      const cell = `${key}[${identity}]`;
      const unchanged = ['==', `before.${cell}`, `after.${cell}`];
      return roles.reduce((expr, role) => ['||', ['==', role, identity], expr], unchanged);
    });
    return {
      label, text: `preserve ${key} except ${roles.join(' ')}`,
      expr: clauses.reduce((a, b) => ['&&', a, b]),
    };
  }

  const laws = [];
  do {
    if (accept('law')) {
      const label = identifier();
      if (laws.some(law => law.label === label)) throw Error(`Duplicate law: ${label}`);
      take(':');
      if (accept('preserve')) laws.push(preservation(label));
      else {
        const condition = combine(term(), take(/^(?:<=?|>=?|==|!=)$/, 'a comparison'), term());
        laws.push({ label, expr: condition.expr });
      }
    } else {
      take('conserve');
      const first = quantity(false);
      const keys = [first.key];
      while (accept('+')) {
        const next = quantity(false);
        sameUnit('conserve', first.unit, next.unit);
        keys.push(next.key);
      }
      const sum = side => keys.map(key => `${side}.${key}`).reduce((a, b) => ['+', a, b]);
      laws.push({ keys, unit: first.unit, expr: ['==', sum('before'), sum('after')] });
    }
  } while (peek() === 'conserve' || peek() === 'law');
  take('}');
  if (peek()) throw Error(`Unexpected token: ${peek()}`);
  return { name, fields: [...fields.values()], facts: [...facts.values()], laws };
}
