// A place's hue (Joy, #1679): which of the Look's joy colors each of the
// rail's places wears, as `--place`, on its icon and the current place's
// tile. The one map, so a place is the same color wherever it shows.

const HUE: Record<string, 1 | 2 | 3 | 4 | 5> = {
  overview: 2,
  boards: 1,
  chat: 3,
  docs: 5,
  machines: 4,
  // Their icons only.
  inbox: 5,
  settings: 3,
};

/** A place's hue as `--place`, for kit.css's rail; none for a place without one. */
export const placeStyle = (key: string) => (HUE[key] ? { "--place": `var(--joy-${HUE[key]})` } : undefined);
