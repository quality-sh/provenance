import { label } from './domain.mjs';
import { allows, domain, solve, symbols } from './solver.mjs';
import { render } from './targets.mjs';
import { sameUnit } from './types.mjs';

export function stateInput(spec, start) {
  const match = /^([a-z][a-z0-9_]*)=(-?\d+)$/.exec(start);
  if (!match) throw Error('Use --start INPUT=VALUE');
  const [, name, value] = match;
  const state = spec.inputs.find(x => x.name === name);
  if (!state) throw Error(`Unknown state input: ${name}`);
  if (!spec.result) throw Error('A sequence requires an integer result');
  sameUnit(`${spec.output} becomes ${name}`, spec.result.unit, state.unit);
  if (+value < state.lo || +value > state.hi) {
    throw Error(`${start} is outside ${state.lo}..=${state.hi}`);
  }
  // Check closure before unrolling. Restricting later inputs to their domain
  // could otherwise hide a permitted result that cannot start the next call.
  if (spec.result.lo < state.lo || spec.result.hi > state.hi) {
    const names = symbols(spec);
    const outside = ['||', ['<', spec.output, state.lo], ['>', spec.output, state.hi]];
    const query = `(and ${domain(spec, names)} ${allows(spec, names)} ${render(outside, names, 'z3')})`;
    const gap = solve([...names.values()], query);
    if (gap) throw Error(`${spec.output}=${gap.get('out')} is outside the state domain of ${name}`);
  }
  return { name, initial: Number(value) };
}

// Minimise and maximise each reachable state over all permitted prefixes.
// Retain the commands, never the solver's choice of intermediate results.
function explore(spec, { name, initial, controls, steps }) {
  const bounds = [];
  const witnesses = new Map();
  const constraints = [];
  const variables = [];
  const commands = [];
  let previous = render(initial, new Map(), 'z3');
  for (let i = 0; i < steps; i++) {
    const names = symbols(spec, `s${i}_`);
    const next = names.get(spec.output);
    const args = controls.map(x => names.get(x.name));
    names.set(name, previous);
    variables.push(...args, next);
    commands.push(...args);
    constraints.push(domain(spec, names), allows(spec, names));
    const query = `(and ${constraints.join(' ')})`;
    function extreme(objective) {
      const model = solve(variables, query, [objective, ...commands]);
      if (!model) throw Error(`No permitted trace reaches step ${i + 1}`);
      const rows = Array.from({ length: steps }, (_, j) =>
        controls.map((x, k) => j <= i ? model.get(commands[j * controls.length + k]) : x.lo));
      witnesses.set(rows.flat().join(','), rows);
      return model.get(next);
    }
    bounds.push({ min: extreme(next), max: extreme(`(- ${next})`) });
    previous = next;
  }
  return { bounds, witnesses: [...witnesses.values()] };
}

function enumerate({ controls, steps, count }) {
  return Array.from({ length: Number(count) }, (_, index) => {
    const rows = [];
    for (let i = 0; i < steps; i++) {
      const row = [];
      for (const { lo, hi } of controls) {
        const size = hi - lo + 1;
        row.push(lo + index % size);
        index = Math.floor(index / size);
      }
      rows.push(row);
    }
    return rows;
  });
}

export function sequencePlan(spec, { start, steps, mode, budget, reason }) {
  const state = stateInput(spec, start);
  const controls = spec.inputs.filter(x => x.name !== state.name);
  const width = controls.reduce((n, x) => n * BigInt(x.hi - x.lo + 1), 1n);
  const count = width ** BigInt(steps);
  const fullCost = count * BigInt(steps);
  const fits = fullCost <= budget && fullCost <= 10000n;
  const method = mode === 'auto' ? (fits ? 'exhaustion' : 'scenarios') : mode;
  function checkCost(cost) {
    if (cost > budget) throw Error(`Sequences require ${cost} calls. The budget permits ${budget}.`);
    if (cost > 10000) throw Error('Sequence generation supports at most 10000 calls');
  }
  if (method === 'exhaustion') checkCost(fullCost);
  const sequence = { ...state, controls, steps, count };
  const { bounds, witnesses } = explore(spec, sequence);
  const sequences = method === 'exhaustion' ? enumerate(sequence) : witnesses;
  const calls = sequences.length * steps;
  checkCost(calls);
  const why = mode !== 'auto' ? 'explicit mode' : fits ? 'within budget'
    : `all sequences require ${fullCost} calls (generation limit 10000)`;
  const coverage = `${sequences.length} of ${count} command sequences, ${calls} calls`;
  return { method, sequence, bounds, sequences, calls, coverage, reason: `${why}; ${reason}` };
}

export function describeSequences(spec, { sequence, method, bounds, sequences, coverage, reason }) {
  const { name, initial, controls, steps } = sequence;
  const lines = [
    `${spec.name}: start ${name}=${initial}, ${steps} steps, ${spec.output} becomes ${name}`,
    `Native checks: ${method}, ${coverage}`,
    `Selection: ${reason}`,
    'Z3: reachable state bounds under the contract:',
  ];
  for (const [i, { min, max }] of bounds.entries()) {
    const detail = min === max ? `=${min} for every permitted trace` : ` min=${min}, max=${max}`;
    lines.push(`  step ${i + 1}: ${name}${detail}`);
  }
  if (method === 'scenarios') {
    lines.push('Commands for the native tests (each step uses the actual result):');
    for (const [i, rows] of sequences.entries()) {
      const commands = rows.map(row =>
        label(Object.fromEntries(controls.map((x, k) => [x.name, row[k]]))) || 'call');
      lines.push(`  ${spec.name}_sequence_${i + 1}: ${commands.join(' -> ')}`);
    }
  }
  return lines.join('\n');
}
