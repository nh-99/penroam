<script setup lang="ts">
// Sketch from words: type what to draw, the installed model draws it on this device, and the
// drawing can be inserted as editable ink. Without a model it says so and points at Settings →
// Advanced. The words and the drawing never leave the device. Generation runs in the backend, so
// this stays responsive while it works; closing the dialog drops a result that arrives later.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { LoaderCircle, Wand2 } from "@lucide/vue";
import Modal from "./ui/Modal.vue";
import Btn from "./ui/Btn.vue";
import { useSketch } from "../stores/sketch";
import { sketchApi, type SketchDrawing } from "../platform/sketch";
import { previewPath } from "../editor/sketch";

const emit = defineEmits<{ close: []; insert: [drawing: SketchDrawing, meta: { prompt: string; seed: number; style: string | null }]; settings: [] }>();
const sketch = useSketch();
onMounted(() => void sketch.init());

const st = computed(() => sketch.status);
const model = computed(() => st.value?.model ?? null);
const styles = computed(() => model.value?.styles ?? []);
const prompt = ref("");
const style = ref("");
const drawing = ref<SketchDrawing | null>(null);
/** What the drawing on show was made from. */
const made = ref<{ prompt: string; seed: number; style: string | null } | null>(null);
const working = ref(false);
const failure = ref<string | null>(null);
let token = 0;
onBeforeUnmount(() => token++);

const busy = computed(() => working.value || !!st.value?.busy);
const canDraw = computed(() => !!model.value && !busy.value && prompt.value.trim().length > 0);
const viewBox = computed(() => (drawing.value ? `-0.03 -0.03 ${drawing.value.width + 0.06} ${drawing.value.height + 0.06}` : "0 0 1 1"));
const path = computed(() => (drawing.value ? previewPath(drawing.value) : ""));
/** The words differ from the ones the drawing on show was made from. */
const changed = computed(() => prompt.value.trim() !== (made.value?.prompt ?? ""));
const empty = computed(() => !!drawing.value && !path.value);

const randomSeed = () => Math.floor(Math.random() * 2 ** 32);

async function draw() {
  if (!canDraw.value) return;
  const request = { prompt: prompt.value.trim(), seed: randomSeed(), style: style.value || null, guidance: null, temperature: null };
  const mine = ++token;
  working.value = true;
  failure.value = null;
  try {
    const result = await sketchApi.generate(request);
    if (mine !== token) return;
    drawing.value = result;
    made.value = { prompt: request.prompt, seed: request.seed, style: request.style };
  } catch (e: any) {
    if (mine === token) failure.value = e?.message ?? String(e);
  } finally {
    if (mine === token) working.value = false;
  }
}

function insert() {
  if (drawing.value && made.value && !empty.value) emit("insert", drawing.value, made.value);
}
</script>

<template>
  <Modal title="Draw from words" @close="emit('close')">
    <div v-if="st && !st.supported" class="space-y-2 text-sm text-muted">
      <p>Drawing from words is not available on this device.</p>
    </div>
    <div v-else-if="!model" class="space-y-3 text-sm" data-testid="sketch-no-model">
      <p class="leading-relaxed text-muted">Drawing from words needs a sketch model file installed on this device. The model draws on this device, so your words are never uploaded.</p>
      <Btn variant="outline" @click="emit('settings')">Open Settings → Advanced</Btn>
    </div>
    <form v-else class="space-y-4" @submit.prevent="draw">
      <label class="block">
        <span class="mb-1.5 block text-sm font-medium">What should it draw?</span>
        <input v-model="prompt" autofocus maxlength="200" placeholder="for example: a neutron" class="h-11 w-full rounded-xl border border-line bg-surface px-3 text-base outline-none focus:border-brand epaper:border-2" />
      </label>
      <label v-if="styles.length" class="block">
        <span class="mb-1.5 block text-sm font-medium">Style</span>
        <select v-model="style" class="h-11 w-full rounded-xl border border-line bg-surface px-3 text-base outline-none focus:border-brand epaper:border-2">
          <option value="">Any</option>
          <option v-for="s in styles" :key="s" :value="s">{{ s }}</option>
        </select>
      </label>

      <div class="relative flex aspect-[4/3] items-center justify-center overflow-hidden rounded-xl border border-line bg-white epaper:border-2" data-testid="sketch-preview">
        <svg v-if="drawing && !empty" class="h-full w-full" :viewBox="viewBox" preserveAspectRatio="xMidYMid meet" role="img" :aria-label="`Drawing of ${made?.prompt ?? ''}`"
          :style="{ opacity: working ? 0.4 : 1 }">
          <path :d="path" fill="none" stroke="#111111" stroke-width="0.012" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <p v-else-if="empty" class="px-4 text-center text-sm text-muted">The model drew nothing. Try different words.</p>
        <p v-else-if="!working" class="px-4 text-center text-sm text-muted">The drawing shows here.</p>
        <div v-if="working" class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-sm text-muted">
          <LoaderCircle :size="28" class="motion-safe:animate-spin epaper:animate-none" aria-hidden="true" />
          <span>Drawing… this can take a while on slower devices.</span>
        </div>
      </div>
      <p class="sr-only" role="status" aria-live="polite">{{ working ? "Drawing" : drawing ? "Drawing ready" : "" }}</p>
      <p v-if="failure" class="text-sm text-danger" role="alert">{{ failure }}</p>
      <p v-else-if="st?.error" class="text-sm text-danger" role="alert">{{ st.error }}</p>

      <div class="flex flex-wrap justify-end gap-2">
        <Btn @click="emit('close')">Cancel</Btn>
        <Btn variant="outline" type="submit" :disabled="!canDraw"><Wand2 :size="16" />{{ drawing ? (changed ? "Draw" : "Another") : "Draw" }}</Btn>
        <Btn variant="primary" :disabled="!drawing || empty || working" @click="insert">Insert</Btn>
      </div>
    </form>
  </Modal>
</template>
