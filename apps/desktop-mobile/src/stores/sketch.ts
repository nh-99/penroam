import { defineStore } from "pinia";
import { shallowRef } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { hasHost } from "../platform/ipc";
import { sketchApi, type SketchStatus } from "../platform/sketch";

/** Sketch-from-words state: the model and worker status, pushed on `sketch://status`. */
export const useSketch = defineStore("sketch", () => {
  const status = shallowRef<SketchStatus | null>(null);
  let unlisten: UnlistenFn | null = null;

  async function init() {
    if (!hasHost() || unlisten) return;
    unlisten = await sketchApi.onStatus((s) => (status.value = s));
    try {
      status.value = await sketchApi.status();
    } catch (e) {
      console.error("sketch status", e);
    }
  }

  function dispose() {
    unlisten?.();
    unlisten = null;
  }

  return { status, init, dispose };
});
