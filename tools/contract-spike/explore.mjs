import { checkHistory } from './laws.mjs';
import { solve } from './solver.mjs';
import { render } from './targets.mjs';

// A pair shares all facts and the entire starting state. Only the next
// state varies. One solution witnesses two choices in the same situation.
function search(spec, pair, violation) {
  const variables = [];
  const constraints = [];
  const costs = [];
  function variable(field, minimize) {
    const name = `v${variables.length}`;
    variables.push(name);
    const lo = field.identity ? 0 : field.lo;
    const hi = field.identity ? field.identity.ids.length - 1 : field.hi;
    constraints.push(render(['&&', ['>=', name, lo], ['<=', name, hi]], new Map(), 'z3'));
    if (minimize) costs.push(lo >= 0 ? name : `(ite (< ${name} 0) (- ${name}) ${name})`);
    return name;
  }
  const fixed = new Map(spec.facts.map(fact => [fact.name, variable(fact, true)]));
  function state(side) {
    const names = new Map();
    const cells = [];
    for (const field of spec.fields) {
      const key = `${side}.${field.name}`;
      const cell = () => {
        const id = variable(field, side === 'before');
        cells.push(id);
        return id;
      };
      if (!field.index) {
        names.set(key, cell());
        continue;
      }
      const ids = field.index.ids;
      const items = ids.map(cell);
      ids.forEach((id, i) => {
        const identity = `${field.index.type}.${id}`;
        names.set(identity, String(i));
        names.set(`${key}[${identity}]`, items[i]);
      });
      names.set(`${key}.sum`, `(+ ${items.join(' ')})`);
      names.set(`${key}.count`, String(items.length));
      for (const fact of spec.facts) {
        if (fact.identity?.type !== field.index.type) continue;
        const role = fixed.get(fact.name);
        const selected = items.reduceRight((rest, item, i) => `(ite (= ${role} ${i}) ${item} ${rest})`);
        names.set(`${key}[${fact.name}]`, selected);
      }
    }
    function read(model) {
      return Object.fromEntries(spec.fields.map(({ name, index }) => {
        const key = `${side}.${name}`;
        const value = index
          ? Object.fromEntries(index.ids.map(id => [id, model.get(names.get(`${key}[${index.type}.${id}]`))]))
          : model.get(names.get(key));
        return [name, value];
      }));
    }
    return { names, cells, read };
  }

  const before = state('before');
  const ends = [state('after')];
  if (pair) {
    ends.push(state('after'));
    const differences = ends[0].cells.map((cell, i) => `(distinct ${cell} ${ends[1].cells[i]})`);
    constraints.push(`(or ${differences.join(' ')})`);
  }
  for (const end of ends) {
    const names = new Map([...fixed, ...before.names, ...end.names]);
    for (const { expr } of spec.laws) constraints.push(render(expr, names, 'z3'));
    if (violation) constraints.push(`(not ${render(violation.expr, names, 'z3')})`);
  }
  const model = solve(variables, `(and ${constraints.join(' ')})`, [`(+ ${costs.join(' ')})`]);
  if (!model) return null;
  const facts = Object.fromEntries(spec.facts.map(({ name, identity }) => {
    const value = model.get(fixed.get(name));
    return [name, identity ? identity.ids[value] : value];
  }));
  return ends.map(end => {
    const states = [before.read(model), end.read(model)];
    const history = spec.facts.length ? { facts, states } : states;
    checkHistory(spec, history);
    return history;
  });
}

export function explore(spec, without) {
  if (spec.fields.some(field => field.list)) throw Error('Cannot explore an unbounded list. Use a finite entity set.');
  const omitted = without && spec.laws.find(law => law.label === without);
  if (without !== undefined && !omitted) throw Error(`Unknown law: ${without}`);
  const active = { ...spec, laws: spec.laws.filter(law => law !== omitted) };
  const histories = search(active, true) ?? search(active, false);
  if (!histories) throw Error(`${spec.name}: No permitted transition`);
  const outcomes = histories.length === 2 ? 'multiple' : 'at most one';
  const report = { domain: spec.name, outcomes, histories };
  if (omitted) {
    report.without = without;
    report.counterexample = search(active, false, omitted)?.[0] ?? null;
  }
  return report;
}
