const compare = new Map([
  ['<', (x, n) => x < n], ['<=', (x, n) => x <= n],
  ['>', (x, n) => x > n], ['>=', (x, n) => x >= n],
  ['==', (x, n) => x === n], ['!=', (x, n) => x !== n],
]);

// A comparison with n can change only at n or n + 1. Split there, then
// join adjacent intervals that have the same result.
export function parse(text) {
  const tokens = text.match(/[a-zA-Z_]\w*|-?\d+|\.\.=|[<>!=]=|&&|\|\||\S/g) ?? [];
  let at = 0;
  function take(pattern, label = pattern) {
    const word = tokens[at++];
    if (!word || !(typeof pattern === 'string' ? word === pattern : pattern.test(word))) {
      throw Error(`Expected ${label}, got ${word ?? 'end of file'}`);
    }
    return word;
  }
  const identifier = () => take(/^[a-z][a-z0-9_]*$/, 'a name');
  function integer() {
    const n = Number(take(/^-?\d+$/, 'an integer'));
    if (n < -2147483648 || n > 2147483647) throw Error('Integer outside the signed 32-bit range');
    return n;
  }
  take('contract');
  const name = identifier();
  take('{');
  take('input');
  const input = identifier();
  take(':');
  const min = integer();
  take('..=');
  const max = integer();
  if (min > max) throw Error('The input domain is empty');
  take('expect');
  const output = identifier();
  if (output === input) throw Error('Input and result must have different names');
  take('=');

  const cuts = new Set([min, max + 1]);
  function comparison() {
    take(input);
    const op = compare.get(tokens[at++]);
    if (!op) throw Error(`Unknown comparison: ${tokens[at - 1]}`);
    const n = integer();
    for (const cut of [n, n + 1]) {
      if (min < cut && cut <= max) cuts.add(cut);
    }
    return x => op(x, n);
  }
  const alternatives = [[comparison()]];
  while (tokens[at] === '&&' || tokens[at] === '||') {
    if (tokens[at++] === '||') alternatives.push([]);
    alternatives.at(-1).push(comparison());
  }
  take('}');
  if (at !== tokens.length) throw Error(`Unexpected token: ${tokens[at]}`);

  const bands = [];
  for (const [lo, hi] of intervals(cuts)) {
    const value = alternatives.some(group => group.every(check => check(lo)));
    if (bands.at(-1)?.value === value) bands.at(-1).hi = hi;
    else bands.push({ lo, hi, value });
  }
  return { name, input, output, bands };
}

function* intervals(cuts) {
  const sorted = [...cuts].sort((a, b) => a - b);
  for (let i = 1; i < sorted.length; i++) yield [sorted[i - 1], sorted[i] - 1];
}

const range = (lo, hi) => lo === hi ? `${lo}` : `${lo}..=${hi}`;

export function plan({ name, input, output, bands }) {
  const size = bands.at(-1).hi - bands[0].lo + 1;
  return [
    `${name}: ${size} inputs`,
    ...bands.map(({ lo, hi, value }) => `${input} ${range(lo, hi)}: ${output} ${value}`),
  ].join('\n');
}

export function diff(before, after) {
  const { name, input, output } = before;
  if (name !== after.name || input !== after.input || output !== after.output) {
    throw Error('Compare the same contract, input and result');
  }
  const cuts = new Set();
  for (const band of [...before.bands, ...after.bands]) {
    cuts.add(band.lo);
    cuts.add(band.hi + 1);
  }
  const valueAt = (spec, x) =>
    spec.bands.find(b => b.lo <= x && x <= b.hi)?.value ?? 'outside';
  const changes = [];
  for (const [lo, hi] of intervals(cuts)) {
    const old = valueAt(before, lo);
    const next = valueAt(after, lo);
    if (old === next) continue;
    changes.push(`${name}: ${input} ${range(lo, hi)}: ${output} ${old} -> ${next}`);
  }
  return changes.join('\n') || `${name}: no change`;
}
