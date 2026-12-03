/** A letter tile in a soft colour picked from the app's name, until Android gives its icon. */
const TILE_COLORS = [
  ['#60a5fa', '#2563eb'],
  ['#34d399', '#059669'],
  ['#f472b6', '#db2777'],
  ['#fbbf24', '#d97706'],
  ['#a78bfa', '#7c3aed'],
  ['#38bdf8', '#0284c7'],
  ['#fb923c', '#ea580c']
];
export function tileColor(key: string) {
  let h = 0;
  for (const c of key) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return TILE_COLORS[h % TILE_COLORS.length];
}
