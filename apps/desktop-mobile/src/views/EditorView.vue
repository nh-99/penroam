<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ArrowLeft, ChevronLeft, ChevronRight, PanelLeft, Plus, LayoutTemplate, FileUp, Download, FileDown, Printer, Settings, LoaderCircle, TriangleAlert, Search, FileText, FileImage, ClipboardCopy, History, File, GalleryVertical, Infinity as InfinityIcon, Check, Users, Eye, MessageSquare, Activity, Wand2 } from "@lucide/vue";
import { useLibrary } from "../stores/library";
import { useSettings } from "../stores/settings";
import { useUi } from "../stores/ui";
import { useEditorHost } from "../composables/useEditorHost";
import { api } from "../platform/ipc";
import Toolbar from "../components/Toolbar.vue";
import PageSidebar from "../components/PageSidebar.vue";
import SaveIndicator from "../components/SaveIndicator.vue";
import SyncIndicator from "../components/SyncIndicator.vue";
import ConflictsDialog from "../components/ConflictsDialog.vue";
import HistoryDialog from "../components/HistoryDialog.vue";
import { useSync } from "../stores/sync";
import SettingsDialog from "../components/SettingsDialog.vue";
import ShareDialog from "../components/ShareDialog.vue";
import CollaboratorStrip from "../components/CollaboratorStrip.vue";
import CommentsDrawer, { type StartKind } from "../components/CommentsDrawer.vue";
import NotificationBell from "../components/NotificationBell.vue";
import ExportDialog from "../components/ExportDialog.vue";
import ActivityDialog from "../components/ActivityDialog.vue";
import { useComments } from "../stores/comments";
import { commentsApi, type AnchorView } from "../platform/comments";
import { useLive } from "../stores/live";
import { liveStatusLabel } from "../platform/live";
import { useSharing } from "../stores/sharing";
import { accessBanner, sharingApi, syncStateLabel, type NotebookAccess } from "../platform/sharing";
import CloudBanner from "../components/CloudBanner.vue";
import SearchPanel from "../components/SearchPanel.vue";
import { useSearch } from "../stores/search";
import type { SketchDrawing } from "../platform/sketch";
import { highlightRects, type SearchHit } from "../platform/search";
import PromptDialog from "../components/PromptDialog.vue";
import SketchDialog from "../components/SketchDialog.vue";
import CanvasModeDialog from "../components/CanvasModeDialog.vue";
import TemplatePreview from "../components/TemplatePreview.vue";
import IconBtn from "../components/ui/IconBtn.vue";
import Menu from "../components/ui/Menu.vue";
import MenuItem from "../components/ui/MenuItem.vue";
import Btn from "../components/ui/Btn.vue";
import type { Tool } from "../editor/engine";
import type { TemplateKind } from "../generated/TemplateKind";
import { modKey } from "../platform/device";

const lib = useLibrary();
const settings = useSettings();
const ui = useUi();
const viewport = ref<HTMLElement | null>(null);
const narrow = ref(window.innerWidth < 768);
const drawerOpen = ref(false);
const showSettings = ref(false);
const settingsTab = ref<string | undefined>(undefined);
const showSketch = ref(false);
/** Sketch from words: puts the drawing on the page as ink and closes the dialog. */
function insertSketch(drawing: SketchDrawing, meta: { prompt: string; seed: number; style: string | null }) {
  if (host.editor.value?.placeSketch(drawing, meta)) showSketch.value = false;
  else ui.error("The drawing could not be placed on this page.");
}
function sketchSettings() {
  showSketch.value = false;
  settingsTab.value = "advanced";
  showSettings.value = true;
}
const showConflicts = ref(false);
const showHistory = ref(false);
const sync = useSync();
function openSync() {
  if ((sync.status?.conflicts ?? 0) > 0) showConflicts.value = true;
  else {
    settingsTab.value = undefined;
    showSettings.value = true;
  }
}
const renaming = ref(false);
const sharing = useSharing();
const showShare = ref(false);
/** What Rust says this device may do with the notebook; null until it answers. */
const access = ref<NotebookAccess | null>(null);
const readOnly = computed(() => !!access.value?.readOnly);
const banner = computed(() => accessBanner(access.value));
/** The shared-notebook entry (sync state, role) of the open notebook, if it is shared. */
const sharedEntry = computed(() => sharing.byNotebook.get(lib.current?.id ?? ""));
async function loadAccess() {
  const id = lib.current?.id;
  if (!id) return;
  try {
    const a = await sharingApi.access(id);
    if (lib.current?.id === id) access.value = a;
  } catch {
    // no host or an older backend: an ordinary, writable notebook
    if (lib.current?.id === id) access.value = null;
  }
}


const blocked = computed(() => narrow.value && drawerOpen.value);
const host = useEditorHost(viewport, blocked);
const st = host.state;
// loaded again when the notebook changes, and when the shared list does (role changed, access removed)
watch([() => lib.current?.id, () => sharing.notebooks], loadAccess, { immediate: true });
watch([readOnly, () => host.editor.value], () => host.setReadOnly(readOnly.value), { immediate: true });
const live = useLive();
const comments = useComments();
/** Comments exist for shared notebooks you are an active member of. */
const commentsOn = computed(() => sharedEntry.value?.state === "active");
watch([() => lib.current?.id, commentsOn], () => void comments.load(commentsOn.value ? (lib.current?.id ?? null) : null), { immediate: true });
const mod = modKey();
const pendingAnchor = ref<AnchorView | null>(null);
/** The thread whose anchor is being chosen again, when re-attaching. */
const reattaching = ref<string | null>(null);
const selfId = computed(() => sync.status?.accountId ?? "");
const startable = computed<Record<StartKind, boolean>>(() => ({
  selection: st.selectionCount > 0,
  element: true,
  text: st.hasTextRange,
  point: true,
  rect: true,
  pdf: st.pageHasPdf,
}));
async function startComment(kind: StartKind) {
  const ed = host.editor.value;
  if (!ed) return;
  reattaching.value = null;
  if (kind === "selection") pendingAnchor.value = ed.selectionAnchor();
  else if (kind === "text") {
    const r = ed.textRangeSelection();
    if (!r) return;
    try {
      pendingAnchor.value = await commentsApi.textAnchor(nb.value.id, r.pageId, r.elementId, r.start, r.end);
    } catch (e) {
      ui.error(`Could not attach to that text: ${(e as Error).message}`);
    }
  } else ed.beginCommentPlacement(kind);
}
function cancelComment() {
  host.editor.value?.cancelCommentPlacement();
  pendingAnchor.value = null;
  reattaching.value = null;
}
// an anchor chosen on the page: a new comment's, or the new place of an orphaned thread
watch(host.commentAnchor, (a) => {
  if (!a) return;
  host.commentAnchor.value = null;
  if (reattaching.value) {
    void comments.reattach(reattaching.value, a);
    reattaching.value = null;
  } else pendingAnchor.value = a;
});
async function submitComment(body: string) {
  const a = pendingAnchor.value;
  if (!a) return;
  pendingAnchor.value = null;
  await comments.createThread(a, body);
}
function locateThread(id: string) {
  const t = comments.find(id);
  const page = t?.placement.kind === "placed" ? t.placement.pageId : t?.placement.lastPageId;
  if (page && nb.value.pageOrder.includes(page)) lib.currentPageId = page;
  comments.focusThread = id;
}
function reattachThread(id: string) {
  reattaching.value = id;
  host.editor.value?.beginCommentPlacement("rect");
}
function openThreadFromMarker(id: string) {
  comments.drawerOpen = true;
  comments.focusThread = id;
}
// markers on the page follow the threads and the open one
watch([() => comments.threads, () => comments.focusThread, () => host.editor.value], () => host.editor.value?.setComments(commentsOn.value ? comments.threads : [], comments.focusThread, openThreadFromMarker), { immediate: true });
// following a notification, or tapping a marker: show the page the thread is on
watch([() => comments.focusThread, () => comments.view], () => {
  const t = comments.focusThread ? comments.find(comments.focusThread) : undefined;
  if (t?.placement.kind === "placed" && nb.value.pageOrder.includes(t.placement.pageId) && lib.currentPageId !== t.placement.pageId) lib.currentPageId = t.placement.pageId;
});
const showExport = ref(false);
const showActivity = ref(false);
function startExport() {
  if (sharedEntry.value) showExport.value = true;
  else void exportNb();
}
/** Other people in this shared notebook now, and the live channel's words for the header. */
const collaborators = computed(() => (sharedEntry.value?.state === "active" ? live.peersOf(lib.current?.id) : []));
const liveLabel = computed(() => (sharedEntry.value?.state === "active" ? liveStatusLabel(live.stateOf(lib.current?.id)) : null));
const pageNumbers = computed(() => Object.fromEntries((lib.current?.pageOrder ?? []).map((id, i) => [id, i + 1])));
const nb = computed(() => lib.current!);
const idx = computed(() => lib.pageIndex);
const canvas = computed(() => !!lib.current?.infiniteCanvas);
/**
 * Infinite canvases start with the page list closed, whatever it was for sheets, so the canvas
 * gets the room; opening it there doesn't change the setting for sheets.
 */
const canvasSidebarOpen = ref(false);
watch([() => lib.current?.id, canvas], () => (canvasSidebarOpen.value = false));
const sidebarOpen = computed(() => (canvas.value ? canvasSidebarOpen.value : settings.s.sidebarOpen));
const sidebarVisible = computed(() => (narrow.value ? drawerOpen.value : sidebarOpen.value));

function onResize() {
  narrow.value = window.innerWidth < 768;
}
onMounted(() => window.addEventListener("resize", onResize));
onBeforeUnmount(() => window.removeEventListener("resize", onResize));

function toggleSidebar() {
  if (narrow.value) drawerOpen.value = !drawerOpen.value;
  else if (canvas.value) canvasSidebarOpen.value = !canvasSidebarOpen.value;
  else settings.s.sidebarOpen = !settings.s.sidebarOpen;
}

function go(i: number) {
  const id = nb.value.pageOrder[i];
  if (id) lib.currentPageId = id;
}
function selectPage(id: string) {
  lib.currentPageId = id;
  if (narrow.value) drawerOpen.value = false;
}
async function addPage(after?: number) {
  if (readOnly.value) return;
  const id = await lib.addPage(after ?? idx.value);
  if (id) lib.currentPageId = id;
}
async function back() {
  try {
    await host.flush();
  } catch (e) {
    ui.error(`Changes are not saved yet: ${(e as Error).message}`, { label: "Retry", run: () => void host.retry() });
    return;
  }
  lib.close();
}
async function importPdf() {
  if (readOnly.value) return;
  if (canvas.value) {
    // the whole document goes onto the page that is open
    const pages = await lib.importPdfForCanvas();
    if (pages) host.editor.value?.placePdfPages(pages);
    return;
  }
  const first = await lib.importPdf();
  if (first) lib.currentPageId = first;
}

/** Asking whether to combine the pages, before infinite canvases go on. */
const askCanvas = ref(false);
function toggleCanvas() {
  if (readOnly.value) return;
  if (!canvas.value && nb.value.pageOrder.length > 1) askCanvas.value = true;
  else void setCanvas(!canvas.value, false);
}
async function setCanvas(on: boolean, collapse: boolean) {
  if (readOnly.value) return;
  askCanvas.value = false;
  try {
    await host.flush();
  } catch (e) {
    ui.error(`Changes are not saved yet: ${(e as Error).message}`, { label: "Retry", run: () => void host.retry() });
    return;
  }
  if (await lib.setInfiniteCanvas(on, collapse)) await host.reload();
}
const search = useSearch();
async function openHit(h: SearchHit) {
  search.panelOpen = false;
  search.pendingHighlight = h.pageId ? { pageId: h.pageId, rects: highlightRects(h) } : null;
  if (h.notebookId === nb.value.id) {
    if (h.pageId && nb.value.pageOrder.includes(h.pageId)) lib.currentPageId = h.pageId;
    return;
  }
  // another notebook: same as leaving through the back button, then open it there
  try {
    await host.flush();
  } catch (e) {
    ui.error(`Changes are not saved yet: ${(e as Error).message}`, { label: "Retry", run: () => void host.retry() });
    return;
  }
  await lib.open(h.notebookId, h.pageId ?? undefined);
}
// outline a search match once its page is on screen
watch(
  [() => search.pendingHighlight, () => host.loading.value, () => host.editor.value],
  () => {
    const p = search.pendingHighlight;
    const ed = host.editor.value;
    if (!p || !ed || host.loading.value || host.session()?.page.id !== p.pageId) return;
    search.pendingHighlight = null;
    ed.showMatches(p.rects);
  },
  { immediate: true },
);

const exportNb = (o: { includeComments?: boolean; includeAuthors?: boolean } = {}) => lib.exportNotebook(nb.value.id, nb.value.title, host.flush, !!o.includeComments, !!o.includeAuthors);
const exportPdf = () => lib.exportPdf(nb.value.id, nb.value.title, host.flush);
const exportText = (markdown: boolean) => lib.exportText(nb.value.id, nb.value.title, markdown, host.flush);
const pageFileName = () => `${nb.value.title} page ${lib.pageIndex + 1}`;
const exportSvg = () => lib.currentPageId && lib.exportPageSvg(lib.currentPageId, pageFileName(), host.flush);
const exportOnePage = () => lib.currentPageId && lib.exportPage(lib.currentPageId, pageFileName(), host.flush);
const copyText = () => lib.currentPageId && lib.copyPageText(lib.currentPageId, host.flush);
/** PNG at twice the page's size in points: sharp on paper and on high-density screens. */
const exportPng = () => {
  const id = lib.currentPageId;
  if (!id) return;
  return lib.exportPagePng(
    pageFileName(),
    async () => {
      const page = await api.loadPage(nb.value.id, id);
      return host.renderPagePng(page, Math.round(page.size.width * 2));
    },
    host.flush,
  );
};
async function openHistory() {
  await host.flush().catch(() => {});
  showHistory.value = true;
}
function onHistoryRestored(pages: string[]) {
  showHistory.value = false;
  void lib.reloadCurrent();
  host.markChanged(pages);
}
const print = () => lib.printNotebook(nb.value.id, lib.currentPageId, host.flush);

const templates: { kind: TemplateKind; label: string }[] = [
  { kind: "blank", label: "Blank" },
  { kind: "ruled", label: "Ruled" },
  { kind: "grid", label: "Grid" },
  { kind: "dotted", label: "Dotted" },
];
function setTemplate(kind: TemplateKind) {
  if (readOnly.value) return;
  host.editor.value?.setTemplate({ kind, spacing: kind === "dotted" ? 20 : kind === "grid" ? 18 : 24 });
}

function setTool(t: Tool) {
  if (readOnly.value && t !== "hand") return;
  host.editor.value?.setTool(t);
}

/** Shortcuts while view-only: looking around, searching, zooming and exporting; nothing that edits. */
function onViewOnlyKey(e: KeyboardEvent, ed: NonNullable<typeof host.editor.value>, m: boolean, k: string) {
  if (m && (k === "f" || k === "k")) {
    e.preventDefault();
    search.panelOpen = true;
  } else if (m && !e.shiftKey && k === "p") {
    e.preventDefault();
    void print();
  } else if (m && (k === "=" || k === "+")) {
    e.preventDefault();
    ed.zoomBy(1.25);
  } else if (m && k === "-") {
    e.preventDefault();
    ed.zoomBy(0.8);
  } else if (m && k === "0") {
    e.preventDefault();
    ed.fit("width");
  } else if (m && ["z", "y", "a", "s", "n"].includes(k)) {
    // undo, redo, select all, save, new page: nothing to do here, and not for the browser either
    e.preventDefault();
  } else if (!m && !e.altKey) {
    if (k === "pagedown" || (k === "arrowright" && st.selectionCount === 0)) go(idx.value + 1);
    else if (k === "pageup" || (k === "arrowleft" && st.selectionCount === 0)) go(idx.value - 1);
  }
}

function onKey(e: KeyboardEvent) {
  const t = e.target as HTMLElement;
  if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
  if (ui.overlays > 0) return;
  const ed = host.editor.value;
  if (!ed) return;
  const m = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  if (k === "escape" && st.placing) {
    cancelComment();
    return;
  }
  if (readOnly.value) return onViewOnlyKey(e, ed, m, k);
  if (m && k === "z") {
    e.preventDefault();
    if (e.shiftKey) ed.redo();
    else ed.undo();
  } else if (m && k === "y") {
    e.preventDefault();
    ed.redo();
  } else if (m && (k === "f" || k === "k")) {
    e.preventDefault();
    search.panelOpen = true;
  } else if (m && k === "s") {
    e.preventDefault();
    host.flush().then(() => ui.success("All changes saved to disk."), (err) => ui.error(`Save failed: ${err.message}`));
  } else if (m && !e.shiftKey && k === "p") {
    e.preventDefault();
    void print();
  } else if (m && e.shiftKey && k === "n") {
    e.preventDefault();
    void addPage();
  } else if (m && (k === "=" || k === "+")) {
    e.preventDefault();
    ed.zoomBy(1.25);
  } else if (m && k === "-") {
    e.preventDefault();
    ed.zoomBy(0.8);
  } else if (m && k === "0") {
    e.preventDefault();
    ed.fit("width");
  } else if (m && k === "a") {
    e.preventDefault();
    ed.setTool("select");
    ed.selectAll();
  } else if (!m && !e.altKey) {
    const tools: Record<string, Tool> = { p: "pen", m: "highlighter", e: "eraser", v: "select", l: "lasso", t: "text", h: "hand" };
    if (tools[k]) ed.setTool(tools[k]);
    else if (k === "r") {
      if (!e.repeat) ed.toggleRuler();
    }
    else if ((k === "[" || k === "]") && st.rulerShown) ed.rotateRulerStep(k === "]" ? 1 : -1);
    else if (k === "delete" || k === "backspace") ed.deleteSelection();
    else if (k === "escape") ed.clearSelection();
    else if (k === "enter" && st.selectionHasText) {
      e.preventDefault();
      ed.editSelectedText();
    } else if (k === "pagedown" || (k === "arrowright" && st.selectionCount === 0)) go(idx.value + 1);
    else if (k === "pageup" || (k === "arrowleft" && st.selectionCount === 0)) go(idx.value - 1);
  }
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

watch(narrow, (n) => {
  if (!n) drawerOpen.value = false;
});
</script>

<template>
  <div class="flex h-full flex-col bg-app safe-x">
    <!-- top strip -->
    <header class="safe-top relative z-30 border-b border-line bg-surface">
      <div class="flex items-center gap-1 px-1.5 py-1">
        <IconBtn label="Back to notebooks" @click="back"><ArrowLeft :size="20" /></IconBtn>
        <IconBtn :label="sidebarVisible ? 'Hide pages' : 'Show pages'" :active="sidebarVisible" @click="toggleSidebar"><PanelLeft :size="20" /></IconBtn>
        <h1 v-if="readOnly" class="min-w-0 truncate px-2 py-1 text-sm font-semibold">{{ nb.title }}</h1>
        <button v-else class="min-w-0 truncate rounded-lg px-2 py-1 text-left text-sm font-semibold hover:bg-surface-2" :title="`Rename “${nb.title}”`" @click="renaming = true">
          {{ nb.title }}
        </button>
        <div class="ml-1 flex items-center">
          <IconBtn label="Previous page" shortcut="PgUp" :disabled="idx <= 0" @click="go(idx - 1)"><ChevronLeft :size="20" /></IconBtn>
          <span class="min-w-12 text-center text-xs tabular-nums text-muted" aria-live="polite">{{ idx + 1 }} / {{ nb.pageOrder.length }}</span>
          <IconBtn label="Next page" shortcut="PgDn" :disabled="idx >= nb.pageOrder.length - 1" @click="go(idx + 1)"><ChevronRight :size="20" /></IconBtn>
        </div>
        <div class="ml-auto flex items-center gap-0.5">
          <SaveIndicator class="mr-1.5" :state="st.saveState" :error="st.saveError" @retry="host.retry()" />
          <CollaboratorStrip class="mr-2" :peers="collaborators" :page-numbers="pageNumbers" :current-page-id="lib.currentPageId" />
          <SyncIndicator class="mr-1" :live="liveLabel" @open="openSync" />
          <component :is="sharedEntry.syncState === 'needsResolution' ? 'button' : 'span'" v-if="sharedEntry && sharedEntry.state !== 'joining'" class="mr-1 hidden whitespace-nowrap text-xs text-muted sm:inline"
            :class="sharedEntry.syncState === 'needsResolution' ? 'underline' : ''" data-testid="shared-sync-state"
            v-bind="sharedEntry.syncState === 'needsResolution' ? { type: 'button', onClick: () => (showConflicts = true) } : {}">Shared · {{ syncStateLabel(sharedEntry.syncState) }}</component>
          <IconBtn label="Search notebooks" :shortcut="`${mod}+F`" @click="search.panelOpen = true"><Search :size="20" /></IconBtn>
          <span v-if="commentsOn" class="relative inline-flex">
            <IconBtn :label="comments.unreadThreads ? `Comments, ${comments.unreadThreads} with new activity` : 'Comments'" :active="comments.drawerOpen" :aria-expanded="comments.drawerOpen" @click="comments.drawerOpen = !comments.drawerOpen"><MessageSquare :size="20" /></IconBtn>
            <span v-if="comments.unreadThreads" class="pointer-events-none absolute right-0.5 top-0.5 min-w-4 rounded-full bg-danger px-1 text-center text-[10px] font-bold leading-4 text-white epaper:border epaper:border-black epaper:bg-black" aria-hidden="true" data-testid="comments-badge">{{ comments.unreadThreads }}</span>
          </span>
          <NotificationBell />
          <IconBtn v-if="!readOnly" label="Add page after this one" :shortcut="`${mod}+Shift+N`" @click="addPage()"><Plus :size="20" /></IconBtn>
          <Menu v-if="!readOnly" label="Page template">
            <template #trigger="{ toggle, open }">
              <IconBtn label="Page template" :aria-expanded="open" aria-haspopup="menu" @click="toggle"><LayoutTemplate :size="20" /></IconBtn>
            </template>
            <MenuItem v-for="t in templates" :key="t.kind" @click="setTemplate(t.kind)">
              <TemplatePreview :kind="t.kind" class="!h-8 !w-6" />{{ t.label }}
            </MenuItem>
            <div class="my-1 border-t border-line" role="separator" />
            <MenuItem role="menuitemcheckbox" :aria-checked="canvas" @click="toggleCanvas">
              <InfinityIcon :size="16" />
              <span class="mr-auto">Infinite canvas</span>
              <Check v-if="canvas" :size="16" aria-hidden="true" />
            </MenuItem>
          </Menu>
          <IconBtn v-if="!readOnly" :label="canvas ? 'Import PDF onto this canvas' : 'Import PDF as pages'" @click="importPdf"><FileUp :size="20" /></IconBtn>
          <IconBtn v-if="!readOnly" label="Draw from words" aria-haspopup="dialog" @click="showSketch = true"><Wand2 :size="20" /></IconBtn>
          <Menu label="Export and print">
            <template #trigger="{ toggle, open }">
              <IconBtn label="Export and print" :aria-expanded="open" aria-haspopup="menu" @click="toggle"><Download :size="20" /></IconBtn>
            </template>
            <MenuItem @click="startExport"><Download :size="16" />Notebook (.penroam, editable)…</MenuItem>
            <MenuItem @click="exportPdf"><FileDown :size="16" />Annotated PDF…</MenuItem>
            <MenuItem @click="print"><Printer :size="16" />Print…</MenuItem>
            <MenuItem @click="exportText(true)"><FileText :size="16" />Markdown (text only)…</MenuItem>
            <MenuItem @click="exportText(false)"><FileText :size="16" />Plain text (text only)…</MenuItem>
            <MenuItem @click="exportPng"><FileImage :size="16" />This page as PNG…</MenuItem>
            <MenuItem @click="exportSvg"><FileImage :size="16" />This page as SVG…</MenuItem>
            <MenuItem @click="exportOnePage"><Download :size="16" />This page (.penroam, editable)…</MenuItem>
            <MenuItem @click="copyText"><ClipboardCopy :size="16" />Copy this page's text</MenuItem>
          </Menu>
          <IconBtn v-if="!readOnly" label="Version history" @click="openHistory"><History :size="20" /></IconBtn>
          <IconBtn v-if="sharedEntry?.state === 'active'" label="Activity" @click="showActivity = true"><Activity :size="20" /></IconBtn>
          <IconBtn :label="sharedEntry && !sharedEntry.owner ? 'People and leaving' : 'Share notebook'" @click="showShare = true"><Users :size="20" /></IconBtn>
          <IconBtn class="hidden sm:inline-flex" label="Settings" @click="settingsTab = undefined; showSettings = true"><Settings :size="20" /></IconBtn>
        </div>
      </div>
      <Toolbar v-if="!narrow" class="border-t border-line" :read-only="readOnly" :state="st" @tool="setTool" @format="host.editor.value?.formatText($event)" @undo="host.editor.value?.undo()" @redo="host.editor.value?.redo()" @ruler="host.editor.value?.toggleRuler()"
        @zoom-in="host.editor.value?.zoomBy(1.25)" @zoom-out="host.editor.value?.zoomBy(0.8)" @fit="host.editor.value?.fit('width')"
        @delete-selection="host.editor.value?.deleteSelection()" @edit-text="host.editor.value?.editSelectedText()" @restyle="(s) => host.editor.value?.restyleSelection(s)" @free-placement="(f) => host.editor.value?.setSelectionFreePlacement(f)" />
      <CloudBanner compact class="border-t border-b-0" />
    </header>

    <div v-if="banner" class="flex items-start gap-2 border-b border-line bg-surface-2 px-3 py-2 text-sm epaper:border-b-2" role="status" data-testid="access-banner">
      <Eye :size="18" class="mt-0.5 shrink-0" aria-hidden="true" />
      <p class="min-w-0 flex-1">{{ banner }}</p>
      <Btn v-if="access?.reason === 'accessRemoved' && sharedEntry" variant="outline" @click="sharing.keepPrivateCopy(sharedEntry).then((c) => c && back())">Keep a private copy</Btn>
    </div>

    <div class="relative flex min-h-0 flex-1">
      <!-- sidebar (wide) / drawer (narrow) -->
      <aside v-if="!narrow && sidebarOpen" class="w-44 shrink-0 border-r border-line bg-surface">
        <PageSidebar :notebook="nb" :current="lib.currentPageId" :thumbs="lib.thumbs" :read-only="readOnly" @select="selectPage" @add="addPage" @delete="lib.deletePage" @reorder="lib.reorder" @restore="lib.restorePage" />
      </aside>
      <template v-if="narrow && drawerOpen">
        <div class="absolute inset-0 z-20 bg-black/25 epaper:bg-white/60" @click="drawerOpen = false" />
        <aside class="absolute inset-y-0 left-0 z-30 w-56 border-r border-line bg-surface shadow-xl epaper:border-r-2">
          <PageSidebar :notebook="nb" :current="lib.currentPageId" :thumbs="lib.thumbs" :read-only="readOnly" @select="selectPage" @add="addPage" @delete="lib.deletePage" @reorder="lib.reorder" @restore="lib.restorePage" />
        </aside>
      </template>

      <!-- canvas -->
      <main class="relative min-w-0 flex-1 bg-desk">
        <div ref="viewport" class="absolute inset-0" aria-label="Page canvas" role="application" />
        <div v-if="host.loading.value" class="pointer-events-none absolute inset-0 flex items-center justify-center"><LoaderCircle :size="28" class="animate-spin text-muted" /></div>
        <div v-if="host.pageError.value" class="absolute inset-0 flex items-center justify-center p-6" role="alert">
          <div class="max-w-sm rounded-2xl border border-line bg-surface p-5 text-center">
            <TriangleAlert :size="28" class="mx-auto mb-2 text-danger" />
            <p class="text-sm font-medium">This page could not be opened</p>
            <p class="mt-1 text-xs text-muted">{{ host.pageError.value }}</p>
            <Btn class="mt-3" variant="outline" @click="host.openPage(lib.currentPageId)">Try again</Btn>
          </div>
        </div>
        <div v-if="nb.pageOrder.length > 0 && !canvas" class="absolute bottom-3 right-3 z-10 flex items-center gap-0.5 rounded-xl border border-line bg-surface p-0.5 shadow-sm epaper:border-2 epaper:shadow-none" role="group" aria-label="Page layout">
          <IconBtn label="One page at a time" :active="!settings.s.continuousScroll" @click="settings.s.continuousScroll = false"><File :size="18" /></IconBtn>
          <IconBtn label="Continuous scrolling" :active="settings.s.continuousScroll" @click="settings.s.continuousScroll = true"><GalleryVertical :size="18" /></IconBtn>
        </div>
        <div v-if="nb.pageOrder.length === 0" class="absolute inset-0 flex items-center justify-center">
          <div class="text-center">
            <p class="text-sm text-muted">This notebook has no pages.</p>
            <Btn v-if="!readOnly" class="mt-3" variant="primary" @click="addPage(-1)"><Plus :size="18" />Add a page</Btn>
          </div>
        </div>
      </main>
      <CommentsDrawer v-if="commentsOn && comments.drawerOpen" :can="startable" :pending="pendingAnchor" :placing="(st.placing as StartKind | null)" :self-id="selfId" :narrow="narrow"
        @close="comments.drawerOpen = false; cancelComment()" @start="startComment" @cancel-start="cancelComment" @submit-new="submitComment" @locate="locateThread" @reattach="reattachThread" />
    </div>

    <!-- bottom tray on narrow screens; it rides above the on-screen keyboard so text formatting stays reachable -->
    <footer v-if="narrow" class="safe-bottom-keyboard relative z-30 border-t border-line bg-surface">
      <Toolbar compact :read-only="readOnly" :state="st" @tool="setTool" @format="host.editor.value?.formatText($event)" @undo="host.editor.value?.undo()" @redo="host.editor.value?.redo()" @ruler="host.editor.value?.toggleRuler()"
        @zoom-in="host.editor.value?.zoomBy(1.25)" @zoom-out="host.editor.value?.zoomBy(0.8)" @fit="host.editor.value?.fit('width')"
        @delete-selection="host.editor.value?.deleteSelection()" @edit-text="host.editor.value?.editSelectedText()" @restyle="(s) => host.editor.value?.restyleSelection(s)" @free-placement="(f) => host.editor.value?.setSelectionFreePlacement(f)" />
    </footer>

    <ConflictsDialog v-if="showConflicts" :notebook-id="nb.id" :current-title="nb.title" @close="showConflicts = false" @resolved="lib.reloadCurrent(); lib.currentPageId && host.markChanged([lib.currentPageId])" />
    <HistoryDialog v-if="showHistory && lib.currentPageId" :notebook="nb" :page-id="lib.currentPageId" :render="(p, w) => host.renderPagePng(p, w, { paper: true })" @close="showHistory = false" @restored="onHistoryRestored" />
    <ActivityDialog v-if="showActivity" :notebook-id="nb.id" :page-numbers="pageNumbers" @close="showActivity = false" @goto="(id) => { showActivity = false; lib.currentPageId = id; }" />
    <ExportDialog v-if="showExport" :title="nb.title" @close="showExport = false" @confirm="(o) => { showExport = false; exportNb(o); }" />
    <ShareDialog v-if="showShare" :notebook-id="nb.id" :title="nb.title" @close="showShare = false" />
    <SettingsDialog v-if="showSettings" :initial-tab="settingsTab" :native-kind="host.native.value?.kind ?? null" @close="showSettings = false" />
    <SketchDialog v-if="showSketch" @close="showSketch = false" @insert="insertSketch" @settings="sketchSettings" />
    <SearchPanel v-if="search.panelOpen" @close="search.panelOpen = false" @open="openHit" />
    <CanvasModeDialog v-if="askCanvas" :pages="nb.pageOrder.length" @close="askCanvas = false" @choose="(c) => setCanvas(true, c)" />
    <PromptDialog v-if="renaming" title="Rename notebook" label="Title" :value="nb.title" confirm="Rename" @close="renaming = false" @submit="(t) => { lib.rename(nb.id, t); renaming = false; }" />
  </div>
</template>
