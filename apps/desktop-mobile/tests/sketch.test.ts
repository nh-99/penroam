import { describe, expect, it } from "vitest";
import { drawingToStrokes, previewPath, sketchRect, sketchSize, SKETCH_GAP_PT, SKETCH_MARGIN_PT, type SketchPlacement } from "../src/editor/sketch";
import type { SketchDrawing } from "../src/platform/sketch";

const drawing: SketchDrawing = {
  width: 1,
  height: 0.5,
  millis: 10,
  strokes: [
    [[0, 0], [1, 0.5]],
    [[0.5, 0.25]], // a lone point is dropped
    [[0, 0.5], [0.5, 0], [1, 0.5]],
  ],
};

let n = 0;
const style = { color: "#123456", penWidth: 3, prompt: "neutron", seed: 7, style: null, z: 10, newId: () => `id${n++}` };

describe("drawingToStrokes", () => {
  it("fills the rectangle and keeps the proportions", () => {
    const out = drawingToStrokes(drawing, [100, 200, 300, 300], style);
    expect(out).toHaveLength(2);
    expect(out[0].points[0]).toMatchObject({ x: 100, y: 200 });
    expect(out[0].points[1]).toMatchObject({ x: 300, y: 300 });
    // a rectangle taller than the drawing centres it vertically
    const tall = drawingToStrokes(drawing, [0, 0, 200, 300], style);
    expect(tall[0].points[0].y).toBeCloseTo(100);
    expect(tall[0].points[1].y).toBeCloseTo(200);
  });
  it("makes ordinary, even ink that records its origin", () => {
    const [s] = drawingToStrokes(drawing, [0, 0, 100, 50], style);
    expect(s).toMatchObject({ type: "ink", tool: "pen", color: "#123456", width: 3, opacity: 1, pressure: false, source: "generated" });
    expect(s.input).toEqual({ api: "sketch", prompt: "neutron", seed: 7 });
    expect(s.points.every((p) => p.pressure === 0.5)).toBe(true);
    expect(s.points.map((p) => p.timeUs)).toEqual([0, 4000]);
  });
  it("gives each stroke its own id and consecutive stacking positions", () => {
    const out = drawingToStrokes(drawing, [0, 0, 100, 50], style);
    expect(new Set(out.map((s) => s.id)).size).toBe(2);
    expect(out.map((s) => s.z)).toEqual([10, 11]);
  });
  it("records the style when one was chosen and ignores non-finite points", () => {
    const [s] = drawingToStrokes({ ...drawing, strokes: [[[0, 0], [NaN, 1], [1, 1]]] }, [0, 0, 10, 5], { ...style, style: "doodle" });
    expect(s.input.style).toBe("doodle");
    expect(s.points).toHaveLength(2);
  });
  it("returns nothing for an empty drawing", () => {
    expect(drawingToStrokes({ ...drawing, strokes: [] }, [0, 0, 10, 10], style)).toEqual([]);
  });
});

describe("sketchSize", () => {
  it("is four rows tall on ruled paper and 120 pt on blank paper", () => {
    expect(sketchSize({ width: 0.5, height: 1 }, 30, 1000)).toEqual({ width: 60, height: 120 });
    expect(sketchSize({ width: 1, height: 1 }, undefined, 1000)).toEqual({ width: 120, height: 120 });
  });
  it("shrinks to the room it has, keeping proportions", () => {
    const s = sketchSize({ width: 1, height: 0.5 }, undefined, 100);
    expect(s).toEqual({ width: 100, height: 50 });
  });
});

const base: SketchPlacement = {
  drawing: { width: 1, height: 1 },
  page: { width: 600, height: 800 },
  canvas: false,
  content: null,
  selection: null,
  visible: [0, 0, 600, 800],
};

describe("sketchRect", () => {
  it("goes in the corner of an empty page", () => {
    expect(sketchRect(base)).toEqual([SKETCH_MARGIN_PT, SKETCH_MARGIN_PT, SKETCH_MARGIN_PT + 120, SKETCH_MARGIN_PT + 120]);
  });
  it("goes below the content of a page, with a gap", () => {
    const r = sketchRect({ ...base, content: [50, 50, 400, 300] });
    expect(r[1]).toBe(300 + SKETCH_GAP_PT);
    expect(r[0]).toBe(SKETCH_MARGIN_PT);
  });
  it("uses the visible part when the content reaches the page end", () => {
    const r = sketchRect({ ...base, content: [0, 0, 600, 790], visible: [0, 300, 600, 800] });
    expect(r[1]).toBe(300 + SKETCH_MARGIN_PT);
    expect(r[3]).toBeLessThanOrEqual(800 - SKETCH_MARGIN_PT);
  });
  it("sits beside a selection, or below it when there is no room", () => {
    const beside = sketchRect({ ...base, selection: [40, 100, 200, 180] });
    expect(beside).toEqual([200 + SKETCH_GAP_PT, 100, 200 + SKETCH_GAP_PT + 120, 220]);
    const below = sketchRect({ ...base, selection: [40, 100, 560, 180] });
    expect(below[0]).toBe(40);
    expect(below[1]).toBe(180 + SKETCH_GAP_PT);
  });
  it("snaps to the rows of ruled paper and is four rows tall", () => {
    const r = sketchRect({ ...base, rowPitch: 32, canvas: true, content: [10, 0, 300, 250] });
    expect(r[1] % 32).toBe(0);
    expect(r[1]).toBeGreaterThanOrEqual(250 + SKETCH_GAP_PT);
    expect(r[3] - r[1]).toBe(128);
    expect(r[0]).toBe(10);
  });
  it("stays inside a column", () => {
    const r = sketchRect({ ...base, rowPitch: 32, canvas: true, column: [0, 0, 400, 900], content: [0, 0, 400, 500], selection: [250, 100, 390, 200] });
    expect(r[2]).toBeLessThanOrEqual(400);
    expect(r[0]).toBeGreaterThanOrEqual(0);
  });
  it("is free on an infinite canvas", () => {
    const r = sketchRect({ ...base, canvas: true, content: [-300, -100, 900, 50] });
    expect(r[0]).toBe(-300);
    expect(r[1]).toBe(50 + SKETCH_GAP_PT);
  });
});

describe("previewPath", () => {
  it("draws each stroke as its own subpath", () => {
    expect(previewPath({ ...drawing, strokes: [[[0, 0], [1, 1]], [[0.5, 0.5], [0.25, 0.75]]] })).toBe("M0 0L1 1M0.5 0.5L0.25 0.75");
  });
  it("is empty for no strokes", () => {
    expect(previewPath({ ...drawing, strokes: [] })).toBe("");
  });
});
