const typeName = /^[A-Z][a-zA-Z0-9]*$/;
const integer = { lo: -2147483648, hi: 2147483647 };

export function lookup(types, name) {
  if (!types.has(name)) throw Error(`Unknown type: ${name}`);
  return types.get(name);
}

export function declarations({ accept, take, number, identifier }, types) {
  while (accept('type')) {
    const type = take(typeName, 'a type name');
    if (types.has(type)) throw Error(`Duplicate type: ${type}`);
    const parent = accept('extends') ? lookup(types, take(typeName, 'a parent type')) : null;
    const fields = new Set();
    const domain = { ...(parent ?? integer), type };
    take('{');
    while (!accept('}')) {
      const field = take(/^(representation|minimum|maximum|unit)$/, 'a type field');
      if (fields.has(field)) throw Error(`Duplicate ${field} in ${type}`);
      fields.add(field);
      if (field === 'minimum') domain.lo = number();
      else if (field === 'maximum') domain.hi = number();
      else if (parent) throw Error(`${type} inherits ${field} from ${parent.type}`);
      else if (field === 'representation') take('integer');
      else domain.unit = identifier();
    }
    if (!parent && !fields.has('representation')) throw Error(`${type} needs a representation`);
    if (domain.lo > domain.hi) throw Error(`The domain of ${type} is empty`);
    if (parent && (domain.lo < parent.lo || domain.hi > parent.hi)) {
      throw Error(`${type} cannot widen ${parent.type} (${parent.lo}..=${parent.hi})`);
    }
    types.set(type, domain);
  }
}

export function sameUnit(context, a, b) {
  if (a !== b) throw Error(`${context}: incompatible units ${a || 'unitless'} and ${b || 'unitless'}`);
}

// Literals take the unit of the other operand. A unitless variable does not.
// Intermediate arithmetic can go outside the domain of either operand.
export function checkUnits({ inputs, output, result, expression, observations }) {
  const units = new Map(inputs.map(x => [x.name, x.unit ?? '']));
  if (result) units.set(output, result.unit ?? '');
  function visit(expr) {
    if (typeof expr === 'number') return null;
    if (typeof expr === 'string') return units.get(expr);
    const [op, left, right] = expr;
    const a = visit(left);
    const b = visit(right);
    if (op === '&&' || op === '||') return null;
    if (a !== null && b !== null) sameUnit(`Operator ${op}`, a, b);
    return a ?? b;
  }
  visit(expression);
  for (const { name, unit, list, clauses } of observations) {
    if (list) units.set(`${name}.count`, '');
    units.set(list ? `${name}.sum` : name, unit ?? '');
    clauses.forEach(visit);
  }
}

export function describeTypes({ inputs, result, output }) {
  const fields = result ? [...inputs, { name: output, ...result }] : inputs;
  return fields.filter(x => x.type).map(({ name, type, lo, hi, unit }) =>
    `${name}: ${type} (${lo}..=${hi}${unit ? ` ${unit}` : ''})`);
}
