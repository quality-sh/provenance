export function qualifies(hours) {
  return hours >= 39;
}

// This function has a deliberate error at the threshold.
export function inclusive(hours) {
  return hours >= 38;
}
