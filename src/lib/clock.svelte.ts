/** Shared ticking clock so relative times and live durations re-render. */
export const clock = $state({ now: Date.now() });

let started = false;

export function startClock() {
  if (started) return;
  started = true;
  setInterval(() => (clock.now = Date.now()), 1000);
}
