import { describe, expect, it } from "vitest";
import { canRemove } from "./syncCharacters";
import type { LinkedCharacter } from "./types";

const c = (id: string, main: boolean, status: string): LinkedCharacter => ({ character_id: id, name: id, faction: 3, outfit_tag: null, main, status });

describe("my characters", () => {
  it("never removes the main or the last confirmed character", () => {
    const list = [c("a", true, "confirmed"), c("b", false, "confirmed"), c("p", false, "pending")];
    expect(canRemove(list, list[0]!)).not.toBeNull();
    expect(canRemove(list, list[1]!)).toBeNull();
    expect(canRemove(list, list[2]!)).toBeNull();
    const last = [c("b", false, "confirmed"), c("r", false, "rejected")];
    expect(canRemove(last, last[0]!)).not.toBeNull();
    expect(canRemove(last, last[1]!)).toBeNull();
  });
});
