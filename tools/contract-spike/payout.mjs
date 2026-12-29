import { debit } from './ledger.mjs';

export function pay(balance, request) {
  if (request > balance) return balance;
  debit(request);
  return balance - request;
}

// Deliberate error: a second entry has no effect on the returned balance.
export function duplicate(balance, request) {
  const remaining = pay(balance, request);
  if (remaining !== balance) debit(request);
  return remaining;
}
