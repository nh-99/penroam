// Sketch from words, editor side: turns a generated drawing into ordinary ink strokes and works
// out where on the page they go. Pure functions only, so the maths is testable without a canvas.
// The strokes are normal page elements (see docs/formats): once inserted they are indistinguishable
// from handwriting except for `source: "generated"` and the prompt kept in `input`.
import type { InkPoint } from "../generated/InkPoint";
import type { Rect } from "./geometry";
import type { SketchDrawing } from "../platform/sketch";
import type { Ink } from "./renderer";

/** Gap between a drawing and the content or selection it sits beside, in points. */
export const SKETCH_GAP_PT = 24;
/** Inset from the page edge on a page with a fixed size, in points. */
export const SKETCH_MARGIN_PT = 24;
/** Height of a drawing on paper without rows, in points. */
export const SKETCH_BLANK_HEIGHT_PT = 120;
/** Height of a drawing on ruled paper, in rows. */
export const SKETCH_ROWS = 4;
/** Fraction of the available width a drawing may take. */
const MAX_WIDTH_SHARE = 0.6;
/** Width a drawing may take where there is no edge to measure (infinite canvas, not a column). */
const FREE_CANVAS_WIDTH_PT = 480;
/** Stand-in pen speed: microseconds between samples, so replay and smoothing see a plausible stroke. */
const SAMPLE_INTERVAL_US = 4000;

/** What the placement needs to know about the open page. */
export interface SketchPlacement {
  /** The drawing's own proportions (`width` and `height`, longer side 1). */
  drawing: { width: number; height: number };
  /** Row pitch of the paper in points, when it has rows. */
  rowPitch?: number;
  /** The page size in points. */
  page: { width: number; height: number };
  /** An infinite canvas: nothing bounds the page below or to the right. */
  canvas: boolean;
  /** A canvas of ruled paper: its width is fixed, `[x0, y0, x1, y1]`. */
  column?: Rect | null;
  /** The bounds of everything on the page. */
  content: Rect | null;
  /** The bounds of the current selection, when there is one. */
  selection: Rect | null;
  /** The part of the page on screen. */
  visible: Rect;
}

const roundUp = (v: number, pitch?: number) => (pitch ? Math.ceil(v / pitch) * pitch : v);

/** The size a drawing is inserted at: about `SKETCH_ROWS` rows tall on ruled paper, never wider than `maxWidth`. */
export function sketchSize(drawing: { width: number; height: number }, rowPitch: number | undefined, maxWidth: number): { width: number; height: number } {
  const aspect = drawing.width > 0 && drawing.height > 0 ? drawing.width / drawing.height : 1;
  let height = rowPitch ? rowPitch * SKETCH_ROWS : SKETCH_BLANK_HEIGHT_PT;
  let width = height * aspect;
  if (width > maxWidth) {
    width = Math.max(1, maxWidth);
    height = width / aspect;
  }
  return { width, height };
}

/**
 * Where the drawing goes, as a rectangle in page points. Beside the selection when there is room,
 * else below it; with no selection, below the existing content (as imported PDF pages are), or, on
 * a page of fixed size where that is past the end, in the visible part. Rows are respected on
 * ruled paper so the drawing sits on the lines.
 */
export function sketchRect(p: SketchPlacement): Rect {
  const sp = p.rowPitch;
  const column = p.column ?? null;
  const left = column ? column[0] : p.canvas ? -Infinity : 0;
  const right = column ? column[2] : p.canvas ? Infinity : p.page.width;
  const span = Number.isFinite(right - left) ? right - left - (p.canvas ? 0 : 2 * SKETCH_MARGIN_PT) : FREE_CANVAS_WIDTH_PT / MAX_WIDTH_SHARE;
  const size = sketchSize(p.drawing, sp, span * MAX_WIDTH_SHARE);
  const { width: w, height: h } = size;
  const bounded = !p.canvas; // a page of fixed size
  const minX = Number.isFinite(left) ? left + (bounded ? SKETCH_MARGIN_PT : 0) : -Infinity;
  const maxX = Number.isFinite(right) ? right - (bounded ? SKETCH_MARGIN_PT : 0) - w : Infinity;
  const clampX = (x: number) => Math.min(Math.max(x, minX), Math.max(minX, maxX));

  let x: number, y: number;
  const sel = p.selection;
  if (sel) {
    if (sel[2] + SKETCH_GAP_PT + w <= maxX + 1e-6) {
      x = sel[2] + SKETCH_GAP_PT;
      y = sel[1];
    } else {
      x = clampX(sel[0]);
      y = roundUp(sel[3] + SKETCH_GAP_PT, sp);
    }
  } else if (p.content) {
    x = clampX(column ? column[0] : p.canvas ? p.content[0] : SKETCH_MARGIN_PT);
    y = roundUp(p.content[3] + SKETCH_GAP_PT, sp);
  } else {
    x = clampX(Number.isFinite(p.visible[0]) ? Math.max(p.visible[0], 0) + SKETCH_MARGIN_PT : SKETCH_MARGIN_PT);
    y = roundUp(Math.max(p.visible[1], 0) + SKETCH_MARGIN_PT, sp);
  }
  if (bounded) {
    const maxY = p.page.height - SKETCH_MARGIN_PT - h;
    // Past the end of the page: use the visible part instead, so the drawing is where the user is looking.
    if (y > maxY) y = roundUp(Math.max(p.visible[1], 0) + SKETCH_MARGIN_PT, sp);
    y = Math.max(SKETCH_MARGIN_PT, Math.min(y, Math.max(SKETCH_MARGIN_PT, maxY)));
  }
  return [x, y, x + w, y + h];
}

export interface SketchStrokeStyle {
  color: string;
  /** Nominal pen width in points. */
  penWidth: number;
  prompt: string;
  seed: number;
  style: string | null;
  /** First stacking position; strokes take consecutive ones. */
  z: number;
  newId: () => string;
}

/**
 * The drawing as ink strokes filling `rect` (page points), keeping the drawing's proportions and
 * centred in it. Pressure is a constant 0.5 and does not modulate width, so the lines are even.
 * Strokes with fewer than two points are dropped; a single-point stroke would draw as a dot.
 */
export function drawingToStrokes(d: SketchDrawing, rect: Rect, st: SketchStrokeStyle): Ink[] {
  const dw = d.width > 0 ? d.width : 1, dh = d.height > 0 ? d.height : 1;
  const k = Math.min((rect[2] - rect[0]) / dw, (rect[3] - rect[1]) / dh);
  const ox = rect[0] + (rect[2] - rect[0] - dw * k) / 2;
  const oy = rect[1] + (rect[3] - rect[1] - dh * k) / 2;
  const out: Ink[] = [];
  for (const line of d.strokes) {
    const pts = line.filter(([x, y]) => Number.isFinite(x) && Number.isFinite(y));
    if (pts.length < 2) continue;
    const points: InkPoint[] = pts.map(([x, y], i) => ({ x: ox + x * k, y: oy + y * k, pressure: 0.5, tiltX: 0, tiltY: 0, timeUs: i * SAMPLE_INTERVAL_US }));
    out.push({
      type: "ink",
      id: st.newId(),
      z: st.z + out.length,
      tool: "pen",
      color: st.color,
      opacity: 1,
      width: st.penWidth,
      pressure: false,
      source: "generated",
      input: { api: "sketch", prompt: st.prompt, seed: st.seed, ...(st.style ? { style: st.style } : {}) },
      points,
    });
  }
  return out;
}

/** The drawing as an SVG path for the preview, in the drawing's own units (longer side 1). */
export function previewPath(d: SketchDrawing): string {
  const f = (n: number) => Math.round(n * 10000) / 10000;
  return d.strokes
    .filter((s) => s.length > 0)
    .map((s) => s.map(([x, y], i) => `${i ? "L" : "M"}${f(x)} ${f(y)}`).join(""))
    .join("");
}
