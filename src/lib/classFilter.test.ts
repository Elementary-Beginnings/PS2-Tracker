import { describe, expect, it } from "vitest";
import { classMetric, inClass } from "./classFilter";
import type { Analysis, ClassId, EventLine } from "./types";

const line = (kind: string, my: ClassId | null, headshot = false): EventLine => ({
  t: 0, kind, other_id: "1", other_name: "", weapon: "Weapon 1", headshot, vehicle: "", team: 1, enemy_class: null, my_class: my,
});

const analysis = (version: number): Analysis =>
  ({
    data_version: version,
    kills: [line("kill", "medic", true), line("kill", "medic"), line("kill", "heavy_assault"), line("teamkill", "medic"), line("vehicle_kill", "medic")],
    deaths: [line("death", "medic"), line("suicide", "medic"), line("vehicle_lost", "medic"), line("death", "heavy_assault")],
    classes: { enemy: [], own: [{ class: "medic", kills: 2, deaths: 2, secs: 240 }] },
  }) as unknown as Analysis;

describe("class filter", () => {
  it("counts only infantry kills and deaths in the class", () => {
    const x = inClass(analysis(5), "medic")!;
    expect(x.kills.length).toBe(2);
    expect(x.deaths).toBe(2);
    expect(x.hs).toBe(1);
    expect(classMetric(x, "kd")).toBe(1);
    expect(classMetric(x, "kpm")).toBe(0.5);
    expect(classMetric(x, "hsr")).toBe(50);
    expect(classMetric(x, "xp_per_hour")).toBeNull();
  });

  it("leaves gaps where nothing can be said", () => {
    expect(inClass(analysis(3), "medic")).toBeNull();
    const none = inClass(analysis(5), "max")!;
    expect(classMetric(none, "kd")).toBeNull();
    // no time recorded for the class: no KPM, but K/D
    const ha = inClass(analysis(5), "heavy_assault")!;
    expect(classMetric(ha, "kpm")).toBeNull();
    expect(classMetric(ha, "kd")).toBe(1);
  });
});
