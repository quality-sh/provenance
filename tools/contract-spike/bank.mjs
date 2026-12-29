export function withdraw(balance, request) {
  return Math.max(balance - request, 0);
}

export function partial(balance, request) {
  return balance - Math.min(balance, request, 1);
}

// Deliberate error: this function can pay more than the requested amount.
export function empty() {
  return 0;
}
