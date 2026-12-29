const entries = [];

export function debit(amount) {
  entries.push(amount);
}

export function watch() {
  const start = entries.length;
  return () => ({ ledger: entries.slice(start) });
}
