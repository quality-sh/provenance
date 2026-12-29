// The account store commits both changes together.
export function* direct() {
  const accounts = new Map([['Ada', 7], ['Bea', 3]]);
  const snapshot = () => ({ balances: [...accounts.values()], in_transit: [] });
  yield snapshot();
  accounts.set('Ada', accounts.get('Ada') - 4);
  accounts.set('Bea', accounts.get('Bea') + 4);
  yield snapshot();
}

// The journal records dispatch and settlement in separate batches.
function project(entries) {
  const accounts = new Map();
  const pending = new Map();
  for (const { account, payment, change } of entries) {
    const book = account ? accounts : pending;
    const key = account ?? payment;
    book.set(key, (book.get(key) ?? 0) + change);
  }
  return { balances: [...accounts.values()], in_transit: [...pending.values()].filter(x => x !== 0) };
}

function* batches(dropDispatch) {
  const entries = [{ account: 'Ada', change: 7 }, { account: 'Bea', change: 3 }];
  yield project(entries);
  entries.push({ account: 'Ada', change: -4 });
  if (!dropDispatch) entries.push({ payment: 'order', change: 4 });
  yield project(entries);
  if (!dropDispatch) entries.push({ payment: 'order', change: -4 });
  entries.push({ account: 'Bea', change: 4 });
  yield project(entries);
}

export const journal = () => batches(false);
export const lost = () => batches(true);
