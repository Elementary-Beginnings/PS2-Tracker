// What the overlay shows and in which order (Overlay page → Layout), and the
// short weapon names of the overlay. Pure, see overlayLayout.test.ts.
import type { OverlaySettings } from "./types";

export const TILE_KEYS = ["kd", "kd_revived", "kpm", "hsr", "streak", "kills", "deaths", "revives", "xph"] as const;
export type TileKey = (typeof TILE_KEYS)[number];
export const SECTION_KEYS = ["stats", "comparison", "killfeed", "squad", "weapons"] as const;
export type SectionKey = (typeof SECTION_KEYS)[number];

type Layout = Pick<OverlaySettings, "compact" | "show_kd_revived"> & Partial<Pick<OverlaySettings, "tiles" | "sections" | "feed_rows" | "weapon_rows">>;

/** Tiles in display order. Without a stored list (1.3 and older): all,
 *  K/D incl. revives only when switched on, compact = the first four (five
 *  with K/D incl. revives), as before. */
export function tilesOf(o: Layout): TileKey[] {
  const known = (o.tiles ?? []).filter((k): k is TileKey => (TILE_KEYS as readonly string[]).includes(k));
  if (known.length) return [...new Set(known)];
  const all = TILE_KEYS.filter((k) => k !== "kd_revived" || o.show_kd_revived);
  return o.compact ? all.slice(0, o.show_kd_revived ? 5 : 4) : [...all];
}

/** Blocks in display order: the stored order, missing ones appended. */
export function sectionsOf(o: Layout): SectionKey[] {
  const known = (o.sections ?? []).filter((k): k is SectionKey => (SECTION_KEYS as readonly string[]).includes(k));
  const seen = [...new Set(known)];
  return [...seen, ...SECTION_KEYS.filter((k) => !seen.includes(k))];
}

export const feedRowsOf = (o: Layout): number => clampRows(o.feed_rows, o.compact ? 3 : 5);
export const weaponRowsOf = (o: Layout): number => clampRows(o.weapon_rows, 4);
const clampRows = (v: number | undefined, dflt: number) => (v && v > 0 ? Math.min(10, Math.round(v)) : dflt);

/** Moves an item of a list one place up (-1) or down (+1). */
export function move<T>(list: readonly T[], i: number, by: -1 | 1): T[] {
  const j = i + by;
  if (i < 0 || i >= list.length || j < 0 || j >= list.length) return [...list];
  const out = [...list];
  [out[i], out[j]] = [out[j]!, out[i]!];
  return out;
}

/**
 * Short weapon name for the overlay (the live page keeps the full name):
 * the quoted nickname ("Butcher", “Python”), else a model code that carries
 * a digit (LB00, MG-A1, NS-11A, "DMR 99"), else the first word. Names of up
 * to 12 characters stay as they are.
 */
export function shortWeapon(name: string): string {
  const full = name.trim().replace(/\s+/g, " ");
  if (!full) return "";
  const quoted = full.match(/["“”„«»]([^"“”„«»]{2,})["“”„«»]/);
  if (quoted?.[1]) return quoted[1].trim();
  if (full.length <= 12) return full;
  const words = full.split(" ");
  const first = words[0] ?? full;
  const second = words[1] ?? "";
  if (/\d/.test(first)) return first;
  if (/^\d/.test(second) && `${first} ${second}`.length <= 12) return `${first} ${second}`;
  return first.length >= 3 || !second ? first : `${first} ${second}`;
}
