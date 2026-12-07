import { describe, expect, it } from "vitest";
import { WEAPON_KINDS, feedSymbol } from "./weaponIcons";

describe("feed symbols", () => {
  it("uses the weapon for kills, a skull for deaths, the vehicle for vehicle rows", () => {
    expect(feedSymbol("kill")).toBe("weapon");
    expect(feedSymbol("teamkill")).toBe("teamkill");
    expect(feedSymbol("death")).toBe("skull");
    expect(feedSymbol("teamkilled")).toBe("teamkill");
    expect(feedSymbol("suicide")).toBe("skull");
    expect(feedSymbol("vehicle_kill")).toBe("vehicle");
    expect(feedSymbol("vehicle_lost")).toBe("vehicle");
    expect(WEAPON_KINDS.has("kill") && !WEAPON_KINDS.has("death") && !WEAPON_KINDS.has("teamkill")).toBe(true);
  });
});
