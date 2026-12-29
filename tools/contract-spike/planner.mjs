import { comparisons, evaluate } from './domain.mjs';
import { scenarios } from './scenarios.mjs';
import { sequencePlan, describeSequences } from './sequences.mjs';

function positive(text, flag) {
  if (!/^[1-9]\d*$/.test(text) || !Number.isSafeInteger(Number(text))) {
    throw Error(`--${flag} needs a positive integer`);
  }
  return Number(text);
}

export function policy(options) {
  const mode = options.mode ?? 'auto';
  if (!['auto', 'examples', 'property', 'exhaustion', 'scenarios'].includes(mode)) {
    throw Error('Select --mode auto, examples, property, exhaustion or scenarios');
  }
  const seed = positive(options.seed ?? '1', 'seed');
  const { start } = options;
  let steps;
  if (start !== undefined || options.steps !== undefined) {
    if (!start || !options.steps) throw Error('Supply both --start INPUT=VALUE and --steps N');
    steps = positive(options.steps, 'steps');
    if (steps > 16) throw Error('Use at most 16 steps per sequence');
    if (!['auto', 'exhaustion', 'scenarios'].includes(mode)) {
      throw Error('Sequences support --mode auto, exhaustion or scenarios');
    }
  }
  if (seed > 0xffffffff) throw Error('--seed must fit in 32 bits');
  const limit = positive(options.budget ?? '256', 'budget');
  let budget = limit;
  let reason = `case limit ${limit}`;
  if (options['time-ms'] !== undefined || options['case-us'] !== undefined) {
    const ms = positive(options['time-ms'], 'time-ms');
    const us = positive(options['case-us'], 'case-us');
    const timedCalls = BigInt(ms) * 1000n / BigInt(us);
    if (timedCalls < limit) budget = Number(timedCalls);
    if (!budget) throw Error('The estimated time budget cannot fit one case');
    reason += `, ${ms} ms at ${us} µs per call (estimate)`;
  }
  return { mode, budget, seed, reason, start, steps };
}

// Each term is linear. Hold the other values at an endpoint and vary
// one input to find where the two sides of a comparison are equal.
function* boundaries({ inputs, expression, output, result }) {
  const low = inputs.map(x => x.lo);
  const high = inputs.map(x => x.hi);
  yield low;
  yield high;
  for (const base of [low, high]) {
    const fixed = Object.fromEntries(inputs.map(({ name }, i) => [name, base[i]]));
    if (result) fixed[output] = base === low ? result.lo : result.hi;
    for (const [, a, b] of comparisons(expression)) {
      for (const [i, { name }] of inputs.entries()) {
        const gap = x => {
          const values = { ...fixed, [name]: x };
          return evaluate(a, values) - evaluate(b, values);
        };
        const intercept = gap(0);
        const slope = gap(1) - intercept;
        if (slope === 0) continue;
        const n = Math.floor(-intercept / slope);
        for (const x of [n, n - 1, n + 1]) yield base.with(i, x);
      }
    }
  }
  for (const [i, { lo, hi }] of inputs.entries()) {
    for (const x of [hi, lo + 1, hi - 1, 0]) yield low.with(i, x);
    for (let j = 0; j < i; j++) {
      const middle = Math.floor((Math.max(lo, inputs[j].lo) + Math.min(hi, inputs[j].hi)) / 2);
      for (const x of [middle, middle - 1, middle + 1]) yield low.with(j, middle).with(i, x);
    }
  }
}

// Select a reproducible corpus at compile time so every target sees
// the same tuples, even when the host languages have different generators.
function corpus(spec, count, mode, seed) {
  if (count > 10000) throw Error('Use a budget of at most 10000 for generated samples');
  const unique = new Map();
  const add = row => unique.set(row.join(','), row);
  for (const row of boundaries(spec)) {
    if (row.every((x, i) => x >= spec.inputs[i].lo && x <= spec.inputs[i].hi)) add(row);
    if (unique.size === count) break;
  }
  const boundary = unique.size;
  if (mode === 'property') {
    let state = seed >>> 0;
    function random() {
      state = (state + 0x6d2b79f5) >>> 0;
      let x = Math.imul(state ^ (state >>> 15), state | 1);
      x ^= x + Math.imul(x ^ (x >>> 7), x | 61);
      return ((x ^ (x >>> 14)) >>> 0) / 2 ** 32;
    }
    for (let trial = 0; unique.size < count && trial < 32 * count; trial++) {
      add(spec.inputs.map(({ lo, hi }) => lo + Math.floor(random() * (hi - lo + 1))));
    }
  }
  return { cases: [...unique.values()], boundary };
}

export function select(spec, settings) {
  if (settings.start) return sequencePlan(spec, settings);
  const { mode, budget, seed, reason } = settings;
  const fits = spec.count <= BigInt(budget);
  if (mode === 'exhaustion' && !fits) {
    throw Error(`Exhaustion requires ${spec.count} calls. The budget permits ${budget}.`);
  }
  const method = mode === 'auto' ? (fits ? 'exhaustion' : 'property') : mode;
  const why = mode === 'auto' ? `${fits ? 'within' : 'above'} budget` : 'explicit mode';
  const plan = { method, seed, reason: `${why} (${reason})` };
  if (method === 'scenarios') return { ...plan, ...scenarios(spec, budget) };
  if (method === 'exhaustion') return { ...plan, calls: Number(spec.count) };
  const sample = corpus(spec, fits ? Number(spec.count) : budget, method, seed);
  return { ...plan, ...sample, calls: sample.cases.length };
}

export function explain(spec, selection) {
  if (selection.sequence) return describeSequences(spec, selection);
  const { method, calls, boundary, seed, reason } = selection;
  const lines = [`Native checks: ${method}, ${calls} of ${spec.count} inputs`, `Selection: ${reason}`];
  if (boundary) lines.push(`${boundary} boundary cases` +
    (method === 'property' ? `, ${calls - boundary} generated cases (seed ${seed})` : ''));
  lines.push(calls < spec.count ? 'Partial coverage. Untested inputs remain.' : 'Full input coverage planned.');
  if (selection.tests) {
    lines.push('', ...selection.tests.map(t => t.description), ...selection.notes);
  }
  return lines.join('\n');
}

export function coverageChange(before, after, settings) {
  const a = select(before, settings);
  const b = select(after, settings);
  const oldFull = BigInt(a.calls) === before.count;
  const newFull = BigInt(b.calls) === after.count;
  if (a.method === b.method && oldFull === newFull) return '';
  const effect = oldFull && !newFull ? 'loss of full input coverage'
    : newFull ? 'full input coverage' : 'partial input coverage';
  return `\nNative checks: ${a.method} -> ${b.method}; ${effect} planned`;
}
