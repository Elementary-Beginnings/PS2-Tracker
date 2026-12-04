// The icons are inserted as markup ({@html} in Icon.svelte): only plain SVG
// shapes, nothing that could run or load anything.
// @ts-expect-error -- runs under Node in vitest; @types/node is not a dependency
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { icons } from "./icons";

const SHAPES = new Set(["path", "circle", "line", "polyline", "polygon", "rect"]);
const ATTRS = new Set(["d", "cx", "cy", "r", "x", "y", "x1", "x2", "y1", "y2", "points", "width", "height", "rx"]);

describe("icons", () => {
  for (const [name, svg] of Object.entries(icons)) {
    it(`${name} is plain SVG shapes`, () => {
      const tags = [...svg.matchAll(/<\s*([a-zA-Z]+)([^>]*)\/>/g)];
      expect(tags.length, name).toBeGreaterThan(0);
      // nothing left besides self-closing shape elements
      expect(svg.replace(/<\s*[a-zA-Z]+[^>]*\/>/g, ""), name).toBe("");
      for (const [, tag, attrs] of tags) {
        expect(SHAPES.has(tag ?? ""), `${name}: <${tag}>`).toBe(true);
        for (const [, attr] of (attrs ?? "").matchAll(/([a-zA-Z-]+)=/g)) expect(ATTRS.has(attr ?? ""), `${name}: ${attr}`).toBe(true);
      }
    });
  }

  it("gives every navigation entry its own icon", () => {
    const app = readFileSync(new URL("../main/App.svelte", import.meta.url), "utf8") as string;
    const used = [...app.matchAll(/\{ id: "[a-z]+", label: t\.nav\.[a-zA-Z]+, icon: "([a-zA-Z]+)" \}/g)].map((m) => m[1] ?? "");
    expect(used.length).toBe(9);
    expect(new Set(used).size).toBe(used.length);
    for (const name of used) expect(Object.keys(icons)).toContain(name);
  });
});
