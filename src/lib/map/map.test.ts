import { describe, expect, it } from "vitest";
import raw from "./regions.json";
import { CONTINENTS, HALF, bounds, changes, continentOf, drawn, gridOf, isFront, kind, neighbours, share, WARPGATE, type MapData, type Territory } from "./map";

const data = raw as unknown as MapData;
const indar = data[2]!;
const all = (zone: number, f: number) => Object.fromEntries(data[zone]!.regions.map((r) => [r.id, f]));
const terr = (zones: Territory["zones"], world_id = 10, fetched_at = 100): Territory => ({ world_id, fetched_at, zones });

describe("map data", () => {
  it("has every continent with three warpgates and valid links", () => {
    for (const { id } of CONTINENTS) {
      const c = data[id]!;
      expect(c.regions.filter((r) => r.t === WARPGATE)).toHaveLength(3);
      expect(new Set(c.regions.map((r) => r.id)).size).toBe(c.regions.length);
      for (const [a, b] of c.links) {
        expect(c.regions[a]?.p && c.regions[b]?.p).toBeTruthy();
      }
    }
  });
});

describe("map model", () => {
  it("names grid squares like the game", () => {
    expect(gridOf([-4096, 4096])).toBe("A1");
    expect(gridOf([4096, -4096])).toBe("P16");
    expect(gridOf([10, -10])).toBe("I9");
  });

  it("finds the continent of a zone, instanced ones too", () => {
    expect(continentOf(2)).toBe(2);
    expect(continentOf((5 << 16) | 344)).toBe(344);
    expect(continentOf(96)).toBeNull();
    expect(continentOf(null)).toBeNull();
  });

  it("fits the land of a continent", () => {
    for (const { id } of CONTINENTS) {
      const b = bounds(data[id]!);
      expect(b.w).toBeGreaterThan(3000);
      expect(b.x + b.w / 2).toBeLessThanOrEqual(HALF * 1.1);
      expect(b.y - b.h / 2).toBeGreaterThanOrEqual(-HALF * 1.1);
    }
  });

  it("leaves out the frame of empty sea around Oshur", () => {
    const c = data[344]!;
    expect(drawn(c)).toHaveLength(c.regions.length - 1);
    // land without a base stays
    expect(drawn(data[8]!)).toHaveLength(data[8]!.regions.length);
    expect(bounds(c).w).toBeLessThan(1.8 * HALF);
  });

  it("counts bases without warpgates and sees a locked continent", () => {
    const bases = indar.regions.filter((r) => r.t && r.t !== WARPGATE).length;
    const s = share(indar, all(2, 3));
    expect(s).toEqual({ held: [0, 0, bases], total: bases, locked: 3 });
    const o = all(2, 3);
    o[indar.regions.find((r) => kind(r.t) === "major")!.id] = 1;
    expect(share(indar, o)).toMatchObject({ held: [1, 0, bases - 1], locked: null });
    expect(share(indar, undefined)).toEqual({ held: [0, 0, 0], total: 0, locked: null });
  });

  it("knows the lattice neighbours and the front", () => {
    const [a, b] = indar.links[0]!;
    expect(neighbours(indar, a)).toContain(indar.regions[b]);
    expect(neighbours(indar, b)).toContain(indar.regions[a]);
    expect(isFront(1, 2)).toBe(true);
    expect(isFront(2, 2)).toBe(false);
    expect(isFront(undefined, 2)).toBe(false);
  });

  it("reports captures, but no gaps, other servers or moved warpgates", () => {
    const base = indar.regions.find((r) => r.t === 6)!;
    const gate = indar.regions.find((r) => r.t === WARPGATE)!;
    const before = terr({ 2: all(2, 1) });
    const after = terr({ 2: { ...all(2, 1), [base.id]: 2, [gate.id]: 3 } }, 10, 160);
    expect(changes(before, after, data)).toEqual([{ zone: 2, region: base.id, from: 1, to: 2, at: 160 }]);
    expect(changes(null, after, data)).toEqual([]);
    expect(changes(terr({ 2: all(2, 1) }, 1), after, data)).toEqual([]);
    expect(changes(terr({}), after, data)).toEqual([]);
  });
});
