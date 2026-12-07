import { describe, expect, it } from "vitest";
import { feedRowsOf, move, sectionsOf, shortWeapon, tilesOf, weaponRowsOf } from "./overlayLayout";

const base = { compact: false, show_kd_revived: false };

describe("overlay layout", () => {
  it("keeps the old tiles without a stored list", () => {
    expect(tilesOf(base)).toEqual(["kd", "kpm", "hsr", "streak", "kills", "deaths", "revives", "xph"]);
    expect(tilesOf({ ...base, show_kd_revived: true })[1]).toBe("kd_revived");
    expect(tilesOf({ ...base, compact: true })).toEqual(["kd", "kpm", "hsr", "streak"]);
    expect(tilesOf({ ...base, compact: true, show_kd_revived: true })).toHaveLength(5);
  });
  it("uses the stored tiles and order, unknown keys dropped", () => {
    expect(tilesOf({ ...base, tiles: ["xph", "kd", "bogus", "kd"] })).toEqual(["xph", "kd"]);
    // a stored list wins over compact
    expect(tilesOf({ ...base, compact: true, tiles: ["kills", "deaths", "revives", "kd", "kpm"] })).toHaveLength(5);
  });
  it("orders the blocks and appends missing ones", () => {
    expect(sectionsOf(base)).toEqual(["stats", "comparison", "killfeed", "squad", "weapons"]);
    expect(sectionsOf({ ...base, sections: ["weapons", "stats"] })).toEqual(["weapons", "stats", "comparison", "killfeed", "squad"]);
  });
  it("row counts: defaults and limits", () => {
    expect(feedRowsOf(base)).toBe(5);
    expect(feedRowsOf({ ...base, compact: true })).toBe(3);
    expect(feedRowsOf({ ...base, feed_rows: 8 })).toBe(8);
    expect(feedRowsOf({ ...base, feed_rows: 40 })).toBe(10);
    expect(weaponRowsOf({ ...base, weapon_rows: 0 })).toBe(4);
  });
  it("moves items", () => {
    expect(move(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(move(["a", "b", "c"], 0, -1)).toEqual(["a", "b", "c"]);
    expect(move(["a", "b", "c"], 2, 1)).toEqual(["a", "b", "c"]);
  });
});

describe("short weapon names", () => {
  it("prefers the quoted nickname", () => {
    expect(shortWeapon('T9A "Butcher"')).toBe("Butcher");
    expect(shortWeapon("NS-15M2 “Sweeper” HE")).toBe("Sweeper");
  });
  it("else the model code with a digit", () => {
    expect(shortWeapon("LB00 Python AP")).toBe("LB00");
    expect(shortWeapon("MG-A1 Arbalest")).toBe("MG-A1");
    expect(shortWeapon("PSA-02 Diamondback")).toBe("PSA-02");
    expect(shortWeapon("DMR 99 Long Barrel")).toBe("DMR 99");
  });
  it("keeps short names and falls back to the first word", () => {
    expect(shortWeapon("NS-11A")).toBe("NS-11A");
    expect(shortWeapon("Gauss Rifle")).toBe("Gauss Rifle");
    expect(shortWeapon("Spitfire Auto-Turret")).toBe("Spitfire");
    expect(shortWeapon("  ")).toBe("");
  });
});
