// The icons are inserted as markup ({@html} in Icon.svelte): only plain SVG
// shapes, nothing that could run or load anything.
// @ts-expect-error -- runs under Node in vitest; @types/node is not a dependency
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { icons } from "./icons";

const SHAPES = ["path", "circle", "line", "polyline", "polygon", "rect"];
const ATTRS = ["d", "cx", "cy", "r", "x", "y", "x1", "x2", "y1", "y2", "points", "width", "height", "rx"];
// Allow-list grammar for the whole string: one or more self-closing shape
// elements, each with known attributes whose values are numbers and SVG path
// commands only (letters, digits, space, dot, comma, minus). Nothing is
// stripped or replaced: anything outside the grammar fails the match.
const VALUE = '"[-0-9A-Za-z .,]*"';
const ELEMENT = `<(?:${SHAPES.join("|")})(?: (?:${ATTRS.join("|")})=${VALUE})+/>`;
const WHOLE = new RegExp(`^(?:${ELEMENT})+$`);

describe("icons", () => {
  for (const [name, svg] of Object.entries(icons)) {
    it(`${name} is plain SVG shapes`, () => {
      expect(WHOLE.test(svg), name).toBe(true);
    });
  }

  it("rejects markup outside the allow-list", () => {
    for (const bad of [
      '<script>alert(1)</script>',
      '<path d="M0 0"/><script/>',
      '<path d="M0 0" onload="x"/>',
      '<path d="M0 0"/><<script/>',
      '<image href="x"/>',
      "",
    ])
      expect(WHOLE.test(bad), bad).toBe(false);
  });

  it("gives every navigation entry its own icon", () => {
    const app = readFileSync(new URL("../main/App.svelte", import.meta.url), "utf8") as string;
    const used = [...app.matchAll(/\{ id: "[a-z]+", label: t\.nav\.[a-zA-Z]+, icon: "([a-zA-Z]+)" \}/g)].map((m) => m[1] ?? "");
    expect(used.length).toBe(10);
    expect(new Set(used).size).toBe(used.length);
    for (const name of used) expect(Object.keys(icons)).toContain(name);
  });
});
