import { describe, expect, it, vi } from "vitest";
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";

const api = vi.hoisted(() => ({ generate: vi.fn() }));
vi.mock("../src/platform/sketch", async (orig) => ({
  ...(await orig<typeof import("../src/platform/sketch")>()),
  sketchApi: { ...(await orig<typeof import("../src/platform/sketch")>()).sketchApi, ...api },
}));

const button = (label: string) => Array.from(document.body.querySelectorAll("button")).find((b) => b.textContent?.trim() === label);
const model = { id: "sk", version: "1", name: "Sketch", license: "MIT", styles: ["doodle"] };

describe("sketch dialog", () => {
  it("explains a missing model and offers Settings", async () => {
    setActivePinia(createPinia());
    const { useSketch } = await import("../src/stores/sketch");
    useSketch().status = { model: null, supported: true, busy: false, error: null };
    const SketchDialog = (await import("../src/components/SketchDialog.vue")).default;
    const w = mount(SketchDialog, { attachTo: document.body });
    await flushPromises();
    expect(document.body.textContent).toContain("needs a sketch model file");
    button("Open Settings → Advanced")!.click();
    expect(w.emitted("settings")).toHaveLength(1);
    w.unmount();
  });

  it("draws, previews and inserts with the words and seed that made it", async () => {
    setActivePinia(createPinia());
    const { useSketch } = await import("../src/stores/sketch");
    useSketch().status = { model, supported: true, busy: false, error: null };
    api.generate.mockResolvedValue({ strokes: [[[0, 0], [1, 1]]], width: 1, height: 1, millis: 3 });
    const SketchDialog = (await import("../src/components/SketchDialog.vue")).default;
    const w = mount(SketchDialog, { attachTo: document.body });
    await flushPromises();
    expect(button("Draw")!.disabled).toBe(true);
    const input = document.body.querySelector<HTMLInputElement>('[role="dialog"] input')!;
    input.value = "neutron";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    button("Draw")!.click();
    await flushPromises();
    expect(api.generate).toHaveBeenCalledWith(expect.objectContaining({ prompt: "neutron", style: null }));
    expect(document.body.querySelector('[data-testid="sketch-preview"] path')?.getAttribute("d")).toBe("M0 0L1 1");
    button("Insert")!.click();
    const [drawing, meta] = w.emitted("insert")![0] as any[];
    expect(drawing.strokes).toHaveLength(1);
    expect(meta).toMatchObject({ prompt: "neutron", style: null });
    expect(typeof meta.seed).toBe("number");
    w.unmount();
  });

  it("shows a failure and does not offer to insert", async () => {
    setActivePinia(createPinia());
    const { useSketch } = await import("../src/stores/sketch");
    useSketch().status = { model, supported: true, busy: false, error: null };
    api.generate.mockRejectedValue(new Error("model failed"));
    const SketchDialog = (await import("../src/components/SketchDialog.vue")).default;
    const w = mount(SketchDialog, { attachTo: document.body });
    await flushPromises();
    const input = document.body.querySelector<HTMLInputElement>('[role="dialog"] input')!;
    input.value = "x";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    button("Draw")!.click();
    await flushPromises();
    expect(document.body.textContent).toContain("model failed");
    expect(button("Insert")!.disabled).toBe(true);
    w.unmount();
  });
});
