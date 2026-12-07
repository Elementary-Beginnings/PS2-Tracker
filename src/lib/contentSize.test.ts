import { describe, expect, it } from "vitest";
import { physical } from "./contentSize";

describe("content size", () => {
  it("rounds up to whole physical pixels, never cutting the content", () => {
    expect(physical(336, 1)).toBe(336);
    expect(physical(336.2, 1)).toBe(337);
    // fractional scaling: 268.8 CSS px at 1.25 = 336 physical
    expect(physical(268.8, 1.25)).toBe(336);
    expect(physical(268.9, 1.25)).toBe(337);
    // floating point noise does not add a pixel
    expect(physical(0.1 + 0.2, 10)).toBe(3);
    expect(physical(0, 2)).toBe(1);
  });
});
