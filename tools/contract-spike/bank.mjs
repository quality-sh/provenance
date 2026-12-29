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

export function open(balance) {
  return request => {
    balance = withdraw(balance, request);
    return balance;
  };
}

// Deliberate error: each payment uses the balance at account creation.
export function stale(balance) {
  return request => withdraw(balance, request);
}
