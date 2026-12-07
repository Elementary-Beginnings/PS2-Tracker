// Squad page: search, filter and sort of the managed players. Pure, see
// squadManage.test.ts.
import type { SquadEntry } from "./types";

export type EntryFilter = "all" | "active" | "paused" | "former";
export type EntrySort = "name" | "last" | "sessions";

export function filterEntries(list: SquadEntry[], o: { query: string; filter: EntryFilter; sort: EntrySort }): SquadEntry[] {
  const q = o.query.trim().toLowerCase();
  const out = list.filter((e) => (o.filter === "all" || e.status === o.filter) && (!q || e.name.toLowerCase().includes(q)));
  const byName = (a: SquadEntry, b: SquadEntry) => a.name.localeCompare(b.name, "en", { sensitivity: "base" });
  out.sort((a, b) => {
    if (o.sort === "last") return (b.last_seen ?? -1) - (a.last_seen ?? -1) || byName(a, b);
    if (o.sort === "sessions") return b.sessions - a.sessions || byName(a, b);
    return byName(a, b);
  });
  return out;
}
