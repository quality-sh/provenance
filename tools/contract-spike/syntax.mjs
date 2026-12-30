import { checkUnits, declarations, lookup } from './types.mjs';
import { parseLaws } from './law-syntax.mjs';

function cursor(text) {
  const tokens = text.match(/"[^"\n]*"|[a-zA-Z_]\w*|\d+|\.\.=|[<>!=]=|&&|\|\||\S/g) ?? [];
  let at = 0;
  function take(pattern, label = pattern) {
    const word = tokens[at++];
    if (!word || !(typeof pattern === 'string' ? word === pattern : pattern.test(word))) {
      throw Error(`Expected ${label}, got ${word ?? 'end of file'}`);
    }
    return word;
  }
  function accept(word) {
    if (tokens[at] !== word) return false;
    at++;
    return true;
  }
  const identifier = () => take(/^[a-z][a-z0-9_]*$/, 'a name');
  function number() {
    const sign = accept('-') ? -1 : 1;
    const n = sign * Number(take(/^\d+$/, 'an integer'));
    if (n < -2147483648 || n > 2147483647) throw Error('Integer outside the signed 32-bit range');
    return n;
  }
  return { take, accept, identifier, number, peek: () => tokens[at] };
}

// A leaf is an integer or a declared name. A branch is [operator, left, right].
export function parseSpecification(text, readTypes) {
  const source = cursor(text);
  const { take, accept, identifier, number, peek } = source;
  const types = new Map();
  while (accept('import')) {
    const file = take(/^"[a-zA-Z0-9_-]+\.types"$/, 'a quoted .types file name').slice(1, -1);
    try {
      const library = cursor(readTypes(file));
      declarations(library, types);
      if (library.peek()) throw Error(`Expected a type declaration, got ${library.peek()}`);
    } catch (error) {
      throw Error(`${file}: ${error.message}`);
    }
  }
  declarations(source, types);
  function range(entities) {
    take(':');
    if (entities?.has(peek())) return { identity: entities.get(take(/^[A-Z]/)) };
    if (/^[A-Z]/.test(peek())) return lookup(types, take(/^[A-Z]/));
    const lo = number();
    take('..=');
    const hi = number();
    if (lo > hi) throw Error('The domain is empty');
    return { lo, hi };
  }

  if (accept('domain')) return parseLaws(source, range, types);
  take('contract');
  const name = identifier();
  take('{');
  const inputs = [];
  const names = new Set();
  while (accept('input')) {
    const key = identifier();
    if (names.has(key)) throw Error(`Duplicate input: ${key}`);
    names.add(key);
    inputs.push({ name: key, ...range() });
  }
  if (!inputs.length) throw Error('Expected at least one input');
  const relational = accept('result');
  if (!relational) take('expect');
  const output = identifier();
  if (names.has(output)) throw Error('Input and result must have different names');

  let observation;
  function atom() {
    if (observation && accept(observation.name)) {
      if (!observation.list) return observation.name;
      take('.');
      return `${observation.name}.${take(/^(count|sum)$/, 'count or sum')}`;
    }
    if (observation && accept(output)) return output;
    if (names.has(peek())) return identifier();
    if (/^[a-z]/.test(peek() ?? '')) throw Error(`Unknown input: ${peek()}`);
    return number();
  }
  function term() {
    const left = atom();
    if (peek() === '+' || peek() === '-') return [take(/^[+-]$/), left, atom()];
    return left;
  }
  function comparison() {
    // The result can occur only by itself on the left. This makes the
    // possible result intervals exact without searching the result range.
    const left = !observation && relational && accept(output) ? output : term();
    const op = take(/^(?:<=?|>=?|==|!=)$/, 'a comparison');
    return [op, left, term()];
  }
  function conjunction() {
    let expr = comparison();
    while (accept('&&')) expr = ['&&', expr, comparison()];
    return expr;
  }
  function predicate() {
    let expr = conjunction();
    while (accept('||')) expr = ['||', expr, conjunction()];
    return expr;
  }

  const result = relational ? range() : null;
  take(relational ? 'ensure' : '=');
  const clauses = [predicate()];
  while (relational && accept('ensure')) clauses.push(predicate());
  const expression = clauses.reduce((a, b) => ['&&', a, b]);
  const observations = [];
  while (accept('observe')) {
    if (!result) throw Error('Runtime observations require an integer result');
    const key = identifier();
    if (key === output || names.has(key) || observations.some(o => o.name === key)) {
      throw Error(`Duplicate observation name: ${key}`);
    }
    const domain = range();
    const list = accept('[');
    if (list) take(']');
    observation = { name: key, ...domain, list, clauses: [] };
    take('{');
    take('ensure');
    do {
      const rule = predicate();
      if (!rule.flat(Infinity).some(x => x === key || x === `${key}.count` || x === `${key}.sum`)) {
        throw Error(`An observation check must reference ${key}`);
      }
      observation.clauses.push(rule);
    } while (accept('ensure'));
    take('}');
    observations.push(observation);
  }
  take('}');
  if (peek()) throw Error(`Unexpected token: ${peek()}`);
  const spec = { name, inputs, output, result, expression, clauses, observations };
  checkUnits(spec);
  return spec;
}
