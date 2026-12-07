import { describe, expect, it } from "vitest";
import { filterEntries } from "./squadManage";
import type { SquadEntry } from "./types";

const e = (name: string, status: SquadEntry["status"], sessions: number, last: number | null): SquadEntry => ({
  character_id: name,
  name,
  faction_id: 3,
  status,
  sessions,
  last_seen: last,
  added_at: null,
});
const list = [e("bravo", "active", 3, 300), e("Alpha", "paused", 0, null), e("charlie", "former", 9, 100), e("alpine", "former", 1, 500)];

describe("squad management list", () => {
  it("filters by status and name", () => {
    expect(filterEntries(list, { query: "", filter: "former", sort: "name" }).map((x) => x.name)).toEqual(["alpine", "charlie"]);
    expect(filterEntries(list, { query: "ALP", filter: "all", sort: "name" }).map((x) => x.name)).toEqual(["Alpha", "alpine"]);
    expect(filterEntries(list, { query: "zzz", filter: "all", sort: "name" })).toEqual([]);
  });
  it("sorts by last activity (unknown last) and by sessions", () => {
    expect(filterEntries(list, { query: "", filter: "all", sort: "last" }).map((x) => x.name)).toEqual(["alpine", "bravo", "charlie", "Alpha"]);
    expect(filterEntries(list, { query: "", filter: "all", sort: "sessions" }).map((x) => x.name)).toEqual(["charlie", "bravo", "alpine", "Alpha"]);
  });
  it("does not change the input", () => {
    const copy = [...list];
    filterEntries(list, { query: "", filter: "all", sort: "sessions" });
    expect(list).toEqual(copy);
  });
});
