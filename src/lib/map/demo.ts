// Sample control for the browser preview and the screenshots: each base goes
// to the nearest warpgate.
import { CONTINENTS, WARPGATE, type MapData, type Territory } from "./map";

export function demoTerritory(data: MapData, world_id: number, step = 0): Territory {
  const zones: Territory["zones"] = {};
  CONTINENTS.forEach(({ id }, n) => {
    const c = data[id]!;
    const gates = c.regions.filter((r) => r.t === WARPGATE && r.p);
    zones[id] = Object.fromEntries(
      c.regions.map((r, i) => {
        const d = gates.map((g) => (r.p ? Math.hypot(r.p[0] - g.p![0], r.p[1] - g.p![1]) : 0));
        const near = d.indexOf(Math.min(...d));
        const flip = step > 0 && r.t !== WARPGATE && i % 17 === step % 17;
        return [r.id, n === 3 && r.t !== WARPGATE ? 3 : ((near + n + (flip ? 1 : 0)) % 3) + 1];
      }),
    );
  });
  return { world_id, fetched_at: Math.floor(Date.now() / 1000), zones };
}
