// Embedded in the generated Node test. All observations belong to the
// same call, including when the subject chooses one of several results.
export function instrument(meta, watch, verifyResult, fields, append, run) {
  let call = 0;
  return function observe(invoke, args, step) {
    const inputs = Object.fromEntries(meta.inputs.map((name, i) => [name, args[i]]));
    const record = { ...meta, run, call: ++call, step, inputs, observations: {}, checks: {}, missing: [], failures: [] };
    const { failures, missing } = record;
    let read;
    try {
      read = watch();
    } catch (error) {
      record.observerError = String(error);
    }
    let actual;
    try {
      actual = invoke();
      record.result = actual;
    } catch (error) {
      failures.push(`subject threw: ${error}`);
    }
    let observed;
    try {
      if (typeof read === 'function') observed = read();
    } catch (error) {
      record.observerError = String(error);
    }
    if (!failures.length) {
      try {
        verifyResult(step, ...args, actual);
      } catch (error) {
        failures.push(error.message);
      }
    }
    record.checks[meta.output] = failures.length ? 'fail' : 'pass';
    const values = { ...inputs, [meta.output]: actual };
    for (const { name, type, list, lo, hi, checks } of fields) {
      const value = observed && Object.hasOwn(observed, name) ? observed[name] : undefined;
      if (value == null) {
        missing.push(name);
        record.checks[name] = 'inconclusive';
        continue;
      }
      record.observations[name] = value;
      record.checks[name] = 'fail';
      const valid = x => Number.isInteger(x) && x >= lo && x <= hi;
      if (list ? !Array.isArray(value) || !Array.from(value).every(valid) : !valid(value)) {
        failures.push(`${name} violates ${type ?? `${lo}..=${hi}`}${list ? '[]' : ''}`);
        continue;
      }
      if (list) {
        values[`${name}.count`] = value.length;
        values[`${name}.sum`] = Number(value.reduce((total, x) => total + BigInt(x), 0n));
        if (!Number.isSafeInteger(values[`${name}.sum`])) {
          failures.push(`${name}.sum exceeds the exact integer range`);
          continue;
        }
      } else values[name] = value;
      record.checks[name] = 'pass';
      for (const [clause, needsResult, holds] of checks) {
        if (needsResult && !Number.isInteger(actual)) {
          if (record.checks[name] === 'pass') record.checks[name] = 'inconclusive';
        } else if (!holds(values)) {
          failures.push(clause);
          record.checks[name] = 'fail';
        }
      }
    }
    record.verdict = failures.length ? 'fail' : missing.length ? 'inconclusive' : 'pass';
    const evidence = process.env.CONTRACT_EVIDENCE;
    if (evidence) append(evidence, `${JSON.stringify(record)}\n`);
    if (record.verdict !== 'pass') {
      const where = step ? `step ${step}: ` : '';
      const why = [...failures, ...missing.map(key => `${key} unavailable`)];
      throw Error(`${where}${record.verdict}: ${why.join('; ')}\n${JSON.stringify(record)}`);
    }
    return actual;
  };
}
