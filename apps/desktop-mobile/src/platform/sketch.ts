// Typed facade over the sketch-from-words commands (apps/desktop-mobile/src-tauri/src/sketch.rs).
// A model installed on this device draws the picture; the words typed here never leave it.
// These types mirror the Rust ones by name so generated versions can replace them.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { CommandError, hasHost } from "./ipc";

/** An installed (or inspected) sketch model. */
export type SketchModelInfo = { id: string; version: string; name: string; license: string; styles: string[] };

/** What the sketch worker can do right now. `supported` is false where this build has no way to run models. */
export type SketchStatus = { model: SketchModelInfo | null; supported: boolean; busy: boolean; error: string | null };

/** `style`, `guidance` and `temperature` are null for the model's defaults. */
export type SketchRequest = { prompt: string; seed: number; style: string | null; guidance: number | null; temperature: number | null };

/** Pen-up separated polylines, y down, the longer side of the drawing being 1. */
export type SketchDrawing = { strokes: [number, number][][]; width: number; height: number; millis: number };

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!hasHost()) throw new CommandError("noHost", "Sketching needs the Penroam app.");
  try {
    return await invoke<T>(cmd, args);
  } catch (e: any) {
    if (e && typeof e === "object" && "code" in e) throw new CommandError(e.code, e.message ?? String(e));
    throw new CommandError("io", String(e));
  }
}

export const sketchApi = {
  status: () => call<SketchStatus>("sketch_status"),
  generate: (request: SketchRequest) => call<SketchDrawing>("sketch_generate", { request }),
  inspectModel: (path: string) => call<SketchModelInfo>("sketch_inspect_model", { path }),
  installModel: (path: string) => call<SketchModelInfo>("sketch_install_model", { path }),
  removeModel: () => call<void>("sketch_remove_model"),
  onStatus: (fn: (s: SketchStatus) => void): Promise<UnlistenFn> => listen<SketchStatus>("sketch://status", (e) => fn(e.payload)),
};
