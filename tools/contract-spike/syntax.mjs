// A leaf is an integer or a declared name. A branch is [operator, left, right].
export function parseContract(text) {
  const tokens = text.match(/[a-zA-Z_]\w*|\d+|\.\.=|[<>!=]=|&&|\|\||\S/g) ?? [];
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
  function integer() {
    const sign = accept('-') ? -1 : 1;
    const n = sign * Number(take(/^\d+$/, 'an integer'));
    if (n < -2147483648 || n > 2147483647) throw Error('Integer outside the signed 32-bit range');
    return n;
  }
  function range() {
    take(':');
    const lo = integer();
    take('..=');
    const hi = integer();
    if (lo > hi) throw Error('The domain is empty');
    return { lo, hi };
  }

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

  function atom() {
    if (names.has(tokens[at])) return tokens[at++];
    if (/^[a-z]/.test(tokens[at] ?? '')) throw Error(`Unknown input: ${tokens[at]}`);
    return integer();
  }
  function term() {
    const left = atom();
    if (tokens[at] === '+' || tokens[at] === '-') return [tokens[at++], left, atom()];
    return left;
  }
  function comparison() {
    // The result can occur only by itself on the left. This makes the
    // possible result intervals exact without searching the result range.
    const left = relational && accept(output) ? output : term();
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
  take('}');
  if (at !== tokens.length) throw Error(`Unexpected token: ${tokens[at]}`);
  return { name, inputs, output, result, expression, clauses };
}
