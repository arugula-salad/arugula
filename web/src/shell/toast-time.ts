// How long the status pill's toast stays (Arugula #2370): 4 s for a short
// one, longer for one with more to read, at most 12 s. A click puts any
// of them away sooner.

/** About how many characters a person reads in a second, after the first glance. */
const PER_SECOND = 20;

export function toastMs(message: string): number {
  return Math.min(12_000, 4_000 + Math.max(0, message.length - 60) * (1000 / PER_SECOND));
}
