// Map model: regions and lattice (regions.json) and what the views derive from
// the live control. No DOM here, so it can be tested.
//
// regions.json comes from the Daybreak Census API (map_region, map_hex,
// facility_link). Coordinates in metres, [east, north]; every continent spans
// -4096..4096. The in-game grid has 16 × 16 squares of 512 m: A–P from west to
// east, 1–16 from north to south.

export interface Region {
  id: number;
  /** Name of the base, "" for territory without one. */
  n: string;
  /** Census facility type, 0 without a base. */
  t: number;
  p: [number, number] | null;
  /** Outlines (closed). */
  o: [number, number][][];
}
export interface Continent {
  regions: Region[];
  /** Lattice: pairs of indexes into `regions`. */
  links: [number, number][];
}
export type MapData = Record<number, Continent>;
/** Region id → faction (1 VS, 2 NC, 3 TR, 4 NSO). */
export type Owners = Record<number, number>;
export interface Territory {
  world_id: number;
  fetched_at: number;
  zones: Record<number, Owners>;
  /** The last hour, oldest first. */
  events: FacilityUpdate[];
  /** Captures arrive at once, not only with the next answer of Census. */
  live: boolean;
  captures: Capture[];
  reader: ReaderState;
}
/** A capture under way, read from the in-game map. */
export interface Capture {
  zone: number;
  region: number;
  /** Unix time of the end, null if the digits could not be read. */
  ends: number | null;
  /** The faction the time runs for. */
  leader: number | null;
  /** When it was last seen on the in-game map. */
  seen: number;
}
export type ReaderState = "off" | "no_game" | "no_picture" | "waiting" | "reading";
/** Event `map-timers`. */
export interface TimerUpdate {
  world_id: number;
  captures: Capture[];
  reader: ReaderState;
}
/** A base that changed hands, or was held (`from` equals `to`). */
export interface Change {
  zone: number;
  region: number;
  from: number | null;
  to: number;
  at: number;
  /** Tag of the outfit that captured the base. */
  outfit?: string | null;
}
/** Event `facility-control`; comes a second time when the outfit is known. */
export interface FacilityUpdate extends Change {
  world_id: number;
}

export const HALF = 4096;
export const SQUARE = 512;
export const WARPGATE = 7;

export const CONTINENTS = [
  { id: 2, name: "Indar" },
  { id: 4, name: "Hossin" },
  { id: 6, name: "Amerish" },
  { id: 8, name: "Esamir" },
  { id: 344, name: "Oshur" },
] as const;

/** Servers with a map in Census. */
export const MAP_WORLDS = [10, 1, 40, 19] as const;

const TYPES: Record<number, string> = {
  2: "Amp Station",
  3: "Bio Lab",
  4: "Tech Plant",
  5: "Large Outpost",
  6: "Small Outpost",
  7: "Warpgate",
  8: "Interlink Facility",
  9: "Construction Outpost",
  11: "Containment Site",
  12: "Trident Relay",
  13: "Seapost",
  14: "Large CTF Outpost",
  15: "Small CTF Outpost",
  16: "Amp Station (CTF)",
  17: "Construction Outpost (CTF)",
};
export const typeName = (t: number): string => TYPES[t] ?? "Territory";

export type Kind = "gate" | "major" | "large" | "small";
export function kind(t: number): Kind {
  if (t === WARPGATE) return "gate";
  if ([2, 3, 4, 11, 12, 14, 16].includes(t)) return "major";
  if (t === 5 || t === 8) return "large";
  return "small";
}

export function gridOf([east, north]: [number, number]): string {
  const clamp = (v: number) => Math.max(0, Math.min(15, v));
  const col = clamp(Math.floor((east + HALF) / SQUARE));
  const row = clamp(Math.floor((HALF - north) / SQUARE));
  return `${"ABCDEFGHIJKLMNOP"[col]}${row + 1}`;
}

/** Instanced zones carry the continent in the low 16 bits. */
export function continentOf(zone: number | null | undefined): number | null {
  const id = (zone ?? 0) & 0xffff;
  return CONTINENTS.some((c) => c.id === id) ? id : null;
}

/** "Oshur Vast Expanse": a frame of empty sea along the edge of the square. */
const SEA_FRAME = 18347;
/** Regions to draw. */
export const drawn = (c: Continent): Region[] => c.regions.filter((r) => r.id !== SEA_FRAME);

/** Centre and size of the land in map units (y down, as in the SVG). */
export function bounds(c: Continent): { x: number; y: number; w: number; h: number } {
  let [x0, y0, x1, y1] = [HALF, HALF, -HALF, -HALF];
  for (const r of drawn(c))
    for (const loop of r.o)
      for (const [e, n] of loop) {
        x0 = Math.min(x0, e);
        x1 = Math.max(x1, e);
        y0 = Math.min(y0, -n);
        y1 = Math.max(y1, -n);
      }
  return { x: (x0 + x1) / 2, y: (y0 + y1) / 2, w: x1 - x0, h: y1 - y0 };
}

export interface Share {
  /** Bases held by VS, NC, TR; warpgates do not count. */
  held: [number, number, number];
  total: number;
  /** The faction that holds every base. */
  locked: number | null;
}
export function share(c: Continent, owners: Owners | undefined): Share {
  const held: [number, number, number] = [0, 0, 0];
  let total = 0;
  for (const r of c.regions) {
    const f = owners?.[r.id];
    if (!r.t || r.t === WARPGATE || !f) continue;
    total++;
    if (f <= 3) held[f - 1]!++;
  }
  const i = held.findIndex((n) => n === total && total > 0);
  return { held, total, locked: i < 0 ? null : i + 1 };
}

/** Bases linked to `index`. */
export function neighbours(c: Continent, index: number): Region[] {
  return c.links.flatMap(([a, b]) => (a === index ? [c.regions[b]!] : b === index ? [c.regions[a]!] : []));
}

/** A lattice link between two factions: this is where the fights are. */
export function isFront(a: number | undefined, b: number | undefined): boolean {
  return !!a && !!b && a !== b;
}

/** Bases that changed hands between two answers for the same server. */
export function changes(prev: Territory | null, next: Territory, data: MapData): Change[] {
  if (!prev || prev.world_id !== next.world_id) return [];
  const out: Change[] = [];
  for (const { id: zone } of CONTINENTS) {
    const before = prev.zones[zone];
    const after = next.zones[zone];
    // a continent missing in one answer is a gap in the data, not a capture
    if (!before || !after) continue;
    for (const r of data[zone]?.regions ?? []) {
      const to = after[r.id];
      const from = before[r.id] ?? null;
      // warpgates move when a continent opens again: no capture
      if (!r.t || r.t === WARPGATE || !to || to === from) continue;
      out.push({ zone, region: r.id, from, to, at: next.fetched_at });
    }
  }
  return out;
}

/** With all points held no timer starts with more; with fewer it runs slower. */
export const LONGEST_SECS = 330;
/** Share of the ring that belongs to the faction the time runs for. */
export function progress(ends: number, now: number): number {
  return Math.max(0.03, Math.min(1, 1 - (ends - now) / LONGEST_SECS));
}

/** A name on the map: middle of its upper edge and size, pixels. */
export interface Label {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
  /** Lower comes first; up to 3 is always shown. */
  rank: number;
  /** Upper edge of the second choice, above the symbol. */
  above?: number;
}
type Box = Pick<Label, "x" | "y" | "w" | "h">;
/** The names that fit without covering each other and the place of their upper edge. `taken`: symbols and other text. */
export function placeLabels(labels: Label[], taken: Box[] = []): Map<number, number> {
  const used = [...taken];
  const shown = new Map<number, number>();
  const hits = (a: Box, b: Box) => Math.abs(a.x - b.x) * 2 < a.w + b.w && a.y < b.y + b.h && b.y < a.y + a.h;
  for (const l of labels.toSorted((a, b) => a.rank - b.rank || a.id - b.id)) {
    const at = [l.y, ...(l.above == null ? [] : [l.above])];
    const y = at.find((y) => !used.some((u) => hits({ ...l, y }, u))) ?? (l.rank <= 3 ? l.y : null);
    if (y == null) continue;
    used.push({ ...l, y });
    shown.set(l.id, y);
  }
  return shown;
}

/** "2:05"; at the end "0:00" until the decision is reported. */
export function countdown(ends: number, now: number): string {
  const s = Math.max(0, Math.ceil(ends - now));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
/** Running captures of a continent, the next decision first. */
export function running(captures: Capture[], zone: number): Capture[] {
  return captures.filter((c) => c.zone === zone).sort((a, b) => (a.ends ?? Infinity) - (b.ends ?? Infinity) || a.region - b.region);
}

export const held = (c: Change): boolean => c.from === c.to;

/** Captures stay in the list for an hour. */
export const KEEP_SECS = 3600;
/** The same news from two sources, or one base held several times in a row. */
const SAME_SECS = 300;
/** So many bases of a continent at once: it opened or was locked. */
const BULK = 10;
const BULK_SECS = 15;

/** The log with the new entries, newest first. */
export function addChanges(log: Change[], add: Change[], now: number): Change[] {
  let out = log;
  for (const c of add) {
    const same = (x: Change) => x.zone === c.zone && x.region === c.region && x.to === c.to && held(x) === held(c) && Math.abs(x.at - c.at) < SAME_SECS;
    const old = out.filter(same);
    const newest = old.reduce((a, b) => (b.at > a.at ? b : a), c);
    out = [{ ...newest, outfit: c.outfit ?? newest.outfit ?? old.find((x) => x.outfit)?.outfit }, ...out.filter((x) => !same(x))];
  }
  const bulk = (c: Change) => !held(c) && out.filter((x) => x.zone === c.zone && !held(x) && Math.abs(x.at - c.at) <= BULK_SECS).length >= BULK;
  return out.filter((c) => c.at > now - KEEP_SECS && !bulk(c)).sort((a, b) => b.at - a.at);
}

/** The territory after one base changed hands. */
export function withUpdate(t: Territory, u: FacilityUpdate): Territory {
  if (t.world_id !== u.world_id || t.zones[u.zone]?.[u.region] === u.to) return t;
  return { ...t, zones: { ...t.zones, [u.zone]: { ...t.zones[u.zone], [u.region]: u.to } } };
}

/** A base that is probably fought over. */
export interface Contested {
  region: Region;
  owner: number;
  /** Factions that hold a linked base, the likely attacker first. */
  attackers: number[];
  at: number;
  /** The enemy just took this linked base; without it, the base was just defended. */
  via: Region | null;
}
/**
 * Nobody publishes where a capture is under way. This function, measured on
 * 8,111 decisions (Wainwright and Osprey, 29 and 30 December 2026): a base it
 * names was decided within the next ten minutes in 56 % of the cases (26 %
 * captured), any other base at the front in 7 % (3 %). When it was captured,
 * the first of `attackers` was right in 85 %.
 */
export const CONTESTED_SECS = 600;

/** Factions that can attack a base: they hold a linked one. */
export function attackers(c: Continent, index: number, owners: Owners): number[] {
  const own = owners[c.regions[index]!.id];
  return [...new Set(neighbours(c, index).map((r) => owners[r.id]))].filter((f): f is number => !!f && !!own && f !== own).sort();
}

/** Probably contested bases, the latest news first. `log`: newest first. */
export function contested(c: Continent, zone: number, owners: Owners | undefined, log: Change[], now: number): Contested[] {
  if (!owners) return [];
  const recent = log.filter((x) => x.zone === zone && x.at > now - CONTESTED_SECS);
  if (!recent.length) return [];
  const out: Contested[] = [];
  c.regions.forEach((region, i) => {
    const owner = owners[region.id];
    if (!region.t || region.t === WARPGATE || !owner) return;
    const from = attackers(c, i, owners);
    const here = recent.find((x) => x.region === region.id);
    // just captured and quiet since
    if (!from.length || (here && !held(here))) return;
    const linked = neighbours(c, i);
    const taken = recent.find((x) => !held(x) && x.to !== owner && owners[x.region] === x.to && linked.some((r) => r.id === x.region));
    if (!here && !taken) return;
    const order = taken ? [taken.to, ...from.filter((f) => f !== taken.to)] : from;
    const via = taken && (!here || taken.at > here.at) ? linked.find((r) => r.id === taken.region)! : null;
    out.push({ region, owner, attackers: order, at: Math.max(here?.at ?? 0, taken?.at ?? 0), via });
  });
  return out.sort((a, b) => b.at - a.at);
}
