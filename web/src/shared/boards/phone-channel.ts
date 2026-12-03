// A board opened on its Channel view on a phone (navigation option B,
// Arugula #1813): Home's board rows ask for it, and New's Tell a board asks
// for it with its box to write in. The board's page (./view) takes the ask
// once, as it opens; from anywhere else a board opens on its Lanes.

const asked = new Map<string, "read" | "write">();

/** The next time `board` opens on a phone, open it on its channel; `write`: in its box. */
export const openOnChannel = (board: string, write = false) => void asked.set(board, write ? "write" : "read");

/** What was asked of `board`, once. */
export function takeChannel(board: string): "read" | "write" | undefined {
  const a = asked.get(board);
  asked.delete(board);
  return a;
}
