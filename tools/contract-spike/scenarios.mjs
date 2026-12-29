import { allowedAt, comparisons, label } from './domain.mjs';
import { allows, domain, solve, symbols } from './solver.mjs';
import { conditions, render } from './targets.mjs';

const text = expr => render(expr, new Map(), 'text');
const inputs = (spec, names) => spec.inputs.map(x => names.get(x.name));

function integerScenarios(spec, add, notes) {
  const names = symbols(spec);
  const args = inputs(spec, names);
  const scope = domain(spec, names);
  const clauses = conditions(spec);
  const terms = clauses.map(expr => render(expr, names, 'z3'));
  for (const [i, clause] of clauses.entries()) {
    const id = i === 0 ? 'range' : `ensure_${i}`;
    const test = terms.with(i, `(not ${terms[i]})`);
    // The subject can return any signed 32-bit value, even outside the range.
    const query = `(and ${scope} (<= (- 2147483648) out 2147483647) ${test.join(' ')})`;
    const model = solve([...args, 'out'], query, [...args, '(abs out)', 'out']);
    if (!model) notes.push(`${id} ${text(clause)}: no independent violation`);
    else add(id, names, model, `${text(clause)} rejects ${spec.output}=${model.get('out')}`);
  }

  // Two allowed results for the same inputs demonstrate freedom of choice.
  const other = new Map(names).set(spec.output, 'other');
  const query = `(and ${scope} ${allows(spec, names)} ${allows(spec, other)} (< out other))`;
  const choice = solve([...args, 'out', 'other'], query, args);
  if (choice) add('choice', names, choice, 'more than one result is permitted');
  else notes.push('Every input has exactly one permitted result.');
}

function booleanScenarios(spec, add, notes) {
  const a = symbols(spec);
  const b = symbols(spec, 'b');
  const left = inputs(spec, a);
  const right = inputs(spec, b);
  const terms = [...comparisons(spec.expression)];
  const at = (expr, names) => render(expr, names, 'z3');
  const decision = at(spec.expression, a);
  const distances = left.map((x, i) => `(abs (- ${x} ${right[i]}))`);
  const distance = distances.length === 1 ? distances[0] : `(+ ${distances.join(' ')})`;
  let paired = false;
  for (const [i, term] of terms.entries()) {
    // Flip the decision while all other comparisons keep their truth values.
    const fixed = terms.filter((_, j) => j !== i)
      .map(expr => `(= ${at(expr, a)} ${at(expr, b)})`);
    const query = `(and ${domain(spec, a)} ${domain(spec, b)} (not ${decision})
      ${at(spec.expression, b)} ${fixed.join(' ')})`;
    const variables = [...left, ...right];
    const pair = solve(variables, query, [distance, ...variables]);
    const id = `comparison_${i + 1}`;
    if (!pair) notes.push(`${id} ${text(term)}: no independent pair`);
    else {
      paired = true;
      add(`${id}_false`, a, pair, text(term));
      add(`${id}_true`, b, pair, text(term));
    }
  }
  if (paired) return;
  for (const value of [false, true]) {
    const example = solve(left, `(and ${domain(spec, a)} (= ${decision} ${value}))`, left);
    if (example) add(`outcome_${value}`, a, example, text(spec.expression));
    else notes.push(`${spec.output}=${value} is unreachable`);
  }
}

export function scenarios(spec, budget) {
  const cases = new Map();
  const notes = [];
  function add(id, names, model, reason) {
    const values = Object.fromEntries(spec.inputs.map(({ name }) => [name, model.get(names.get(name))]));
    const key = label(values);
    if (!cases.has(key)) {
      const expected = allowedAt(spec, values);
      cases.set(key, {
        row: Object.values(values), ids: [], description: [`${key} -> ${spec.output}=${expected}`],
      });
    }
    const entry = cases.get(key);
    entry.ids.push(id);
    entry.description.push(`  ${id}: ${reason}`);
  }
  if (spec.result) integerScenarios(spec, add, notes);
  else booleanScenarios(spec, add, notes);
  if (!cases.size) {
    const names = symbols(spec);
    const model = new Map(spec.inputs.map(x => [names.get(x.name), x.lo]));
    add('example', names, model, 'first input in the domain');
  }
  if (cases.size > budget) {
    throw Error(`Scenarios require ${cases.size} calls. The budget permits ${budget}.`);
  }
  const tests = Array.from(cases.values(), ({ row, ids, description }) => ({
    name: `${spec.name}_${ids.join('_')}`, row, description: description.join('\n'),
  }));
  return { tests, notes, calls: tests.length };
}
