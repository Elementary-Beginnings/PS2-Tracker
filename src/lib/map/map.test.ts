import { describe, expect, it } from "vitest";
import raw from "./regions.json";
import { CONTINENTS, HALF, KEEP_SECS, addChanges, attackers, bounds, changes, contested, continentOf, countdown, drawn, gridOf, isFront, kind, neighbours, placeLabels, progress, running, share, withUpdate, WARPGATE, type Capture, type Change, type MapData, type Territory } from "./map";

const data = raw as unknown as MapData;
const indar = data[2]!;
const all = (zone: number, f: number) => Object.fromEntries(data[zone]!.regions.map((r) => [r.id, f]));
const terr = (zones: Territory["zones"], world_id = 10, fetched_at = 100): Territory => ({ world_id, fetched_at, zones, events: [], live: false, captures: [], reader: "off" });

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

  const cap = (region: number, at: number, extra: Partial<Change> = {}): Change => ({ zone: 2, region, from: 1, to: 2, at, ...extra });

  it("lists news once, whoever brings it first", () => {
    // Census answered first, then the stream, then the outfit was looked up
    let log = addChanges([], [cap(7, 1010)], 1010);
    log = addChanges(log, [cap(7, 1000, { outfit: null })], 1011);
    log = addChanges(log, [cap(7, 1000, { outfit: "ELME" })], 1012);
    expect(log).toEqual([cap(7, 1010, { outfit: "ELME" })]);
    // the full list of the app again: nothing doubled
    expect(addChanges(log, [cap(7, 1000, { outfit: "ELME" })], 1040)).toHaveLength(1);
    // taken back and captured again: three entries, newest first
    log = addChanges(log, [cap(7, 1100, { from: 2, to: 1 }), cap(7, 1700)], 1700);
    expect(log.map((c) => c.at)).toEqual([1700, 1100, 1010]);
  });

  it("keeps defended apart from captured and only the last of a series", () => {
    const d = (at: number) => cap(7, at, { from: 2 });
    const log = addChanges([], [cap(7, 1000), d(1050), d(1080), d(1100)], 1100);
    expect(log.map((c) => [c.at, c.from])).toEqual([[1100, 2], [1000, 1]]);
  });

  it("forgets after an hour and ignores a continent that opens or is locked", () => {
    expect(addChanges([cap(7, 1000)], [], 1000 + KEEP_SECS)).toEqual([]);
    const all = Array.from({ length: 12 }, (_, i) => cap(100 + i, 2000 + (i % 3)));
    expect(addChanges([cap(7, 1990 - 60)], all, 2005).map((c) => c.region)).toEqual([7]);
  });

  it("puts a capture on the map of its server only", () => {
    const before = terr({ 2: all(2, 1) });
    const u = { ...cap(indar.regions[0]!.id, 5), world_id: 10 };
    expect(withUpdate(before, u).zones[2]![u.region]).toBe(2);
    expect(before.zones[2]![u.region]).toBe(1);
    expect(withUpdate(before, { ...u, world_id: 1 })).toBe(before);
  });

  describe("probably contested", () => {
    // a base with two linked bases, none of them a warpgate
    const at = indar.regions.findIndex((r, i) => r.t && r.t !== WARPGATE && neighbours(indar, i).filter((n) => n.t !== WARPGATE).length > 1);
    const base = indar.regions[at]!;
    const [next] = neighbours(indar, at).filter((n) => n.t !== WARPGATE);
    const owners = { ...all(2, 1), [next!.id]: 2 };
    const hot = (log: Change[], now = 1100, o = owners) => contested(indar, 2, o, log, now).map((h) => [h.region.id, h.attackers, h.via?.id ?? null]);

    it("is a defended base that an enemy can reach", () => {
      expect(attackers(indar, at, owners)).toEqual([2]);
      expect(hot([cap(base.id, 1000, { from: 1, to: 1 })])).toEqual([[base.id, [2], null]]);
      expect(hot([cap(base.id, 1000, { from: 1, to: 1 })], 1601)).toEqual([]);
      expect(hot([cap(base.id, 1000, { from: 1, to: 1 })], 1100, all(2, 1))).toEqual([]);
      expect(hot([cap(base.id, 1000, { from: 1, to: 1, zone: 4 })])).toEqual([]);
    });

    it("is every enemy base linked to one that was just captured", () => {
      const h = hot([cap(next!.id, 1000)]);
      expect(h).toContainEqual([base.id, [2], next!.id]);
      // not the captured base itself, and only bases of others
      expect(h.map((x) => x[0])).not.toContain(next!.id);
      expect(h).toHaveLength(new Set(neighbours(indar, indar.regions.indexOf(next!)).filter((r) => r.t !== WARPGATE)).size);
      // taken back meanwhile: no way in from there
      expect(hot([cap(next!.id, 1000)], 1100, all(2, 1))).toEqual([]);
      expect(contested(indar, 2, undefined, [cap(next!.id, 1000)], 1100)).toEqual([]);
    });
  });
});

describe("captures under way", () => {
  const c = (region: number, ends: number | null, zone = 6): Capture => ({ zone, region, ends, leader: 1, seen: 0 });
  it("lists the next decision first and unread timers last", () => {
    expect(running([c(1, null), c(2, 90), c(3, 40), c(4, 10, 2)], 6).map((x) => x.region)).toEqual([3, 2, 1]);
  });
  it("counts down to zero", () => {
    expect(countdown(225, 100)).toBe("2:05");
    expect(countdown(100.4, 100)).toBe("0:01");
    expect(countdown(90, 100)).toBe("0:00");
  });
});

describe("labels", () => {
  const l = (id: number, x: number, rank: number, above?: number) => ({ id, x, y: 0, w: 40, h: 12, rank, above });
  it("keeps the important name, moves or drops the other one", () => {
    expect([...placeLabels([l(1, 0, 6), l(2, 10, 5)]).keys()]).toEqual([2]);
    expect(placeLabels([l(1, 0, 6, -30), l(2, 10, 5)]).get(1)).toBe(-30);
    expect(placeLabels([l(1, 0, 3), l(2, 10, 0)]).size).toBe(2);
    expect(placeLabels([l(1, 0, 6)], [{ x: 0, y: 5, w: 10, h: 10 }]).size).toBe(0);
  });
  it("fills the ring until the end", () => {
    expect(progress(330, 0)).toBeCloseTo(0.03);
    expect(progress(165, 0)).toBe(0.5);
    expect(progress(10, 60)).toBe(1);
  });
});
