// Identity colors (Joy, #1679): each project, board, person and agent wears
// one of the Look's five joy colors, picked from its id, so the same thing
// is the same color everywhere, for everyone, with no picker. Identity is
// never a state: it's a chip, a tint, an edge or an avatar, never a mark.

/** Which joy color an id wears, 1 to 5: FNV-1a of the id. */
export function identityOf(id: string): 1 | 2 | 3 | 4 | 5 {
  let h = 0x811c9dc5;
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 0x01000193);
  return (((h >>> 0) % 5) + 1) as 1 | 2 | 3 | 4 | 5;
}

/** An id's color as `--id`, for kit.css's chips, tints and avatars. */
export const idStyle = (id: string) => ({ "--id": `var(--joy-${identityOf(id)})` });
