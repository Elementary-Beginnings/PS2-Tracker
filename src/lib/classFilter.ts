// Analytics: split the values of a stored session by the own class at the
// time of each kill and death (data version 4 and newer).
import type { Analysis, ClassId, EventLine } from "./types";

export const CLASS_ORDER: ClassId[] = ["infiltrator", "light_assault", "medic", "engineer", "heavy_assault", "max"];

/** Metrics that can be split by own class; the others are session totals only. */
export const CLASS_METRICS = new Set(["kd", "kpm", "hsr"]);

const DEATH_KINDS = new Set(["death", "teamkilled", "suicide"]);

export interface InClass {
  kills: EventLine[];
  deaths: number;
  hs: number;
  /** Approximate time played in the class (from the session's class stats). */
  secs: number;
}

/** Kills, deaths, headshots and time of one session in class `c`; `null` for
 *  a session recorded before classes were stored (data version < 4). */
export function inClass(a: Analysis, c: ClassId): InClass | null {
  if (a.data_version < 4) return null;
  const kills = a.kills.filter((k) => k.kind === "kill" && k.my_class === c);
  const deaths = a.deaths.filter((d) => DEATH_KINDS.has(d.kind) && d.my_class === c).length;
  const secs = a.classes?.own.find((o) => o.class === c)?.secs ?? 0;
  return { kills, deaths, hs: kills.filter((k) => k.headshot).length, secs };
}

/** K/D, KPM or HSR (in %) in one class; `null` (a gap in the chart) without
 *  kills or deaths in it, for KPM under one minute in it, or another metric. */
export function classMetric(x: InClass | null, metric: string): number | null {
  if (!x || (x.kills.length === 0 && x.deaths === 0)) return null;
  if (metric === "kd") return x.kills.length / Math.max(1, x.deaths);
  if (metric === "kpm") return x.secs >= 60 ? x.kills.length / (x.secs / 60) : null;
  if (metric === "hsr") return x.kills.length ? (x.hs / x.kills.length) * 100 : null;
  return null;
}
