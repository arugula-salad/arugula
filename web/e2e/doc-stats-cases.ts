// The six tiles of the Doc in Arugula #1676's screenshot ("Per-hour
// estimate"): its fixture page draws them and its spec checks them.
export const TILES = [
  { label: "HTTP, one tab", value: "~720/h" },
  { label: "HTTP, one idle machine", value: "~265/h" },
  { label: "Relay ws frames, one tab", value: "~2,500/h" },
  { label: "DB queries, tab + machine", value: "~11,000/h" },
  { label: "DB writes, tab + machine", value: "~560/h" },
  { label: "Cloud baseline, zero users", value: "~240,000 queries/h" },
];
