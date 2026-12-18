// A daemon's "you're watching" refusal, as the status pill shows it
// (Arugula #2400): information, not an error, so in the pill's plain tone
// and short. The daemon's words (crates/mux's `who_may`, crates/proto's
// `sharing::watching`) name the command that turns remote input on, for
// the API and agents; Settings › Machines says it here.

const WATCHING = "you're watching this session";

/** The pill's line for `message` when it's a "you're watching" refusal;
 * null for anything else. */
export function watchingNote(message: string): string | null {
  if (!message.startsWith(WATCHING)) return null;
  if (message.includes("remote input is off")) return "You're watching: remote typing is off on this machine. Settings › Machines says how to turn it on.";
  return "You're watching this session: you can't type or change it.";
}
