<script setup lang="ts">
import { onMounted, onUnmounted, ref, computed, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { usePlayerStore } from "@/stores/player";
import { useStreamStore } from "@/stores/stream";
import { usePlaylistsStore } from "@/stores/playlists";
import { useQueueStore } from "@/stores/queue";
import { useFileBrowserStore } from "@/stores/fileBrowser";
import { useSoundBoardStore } from "@/stores/soundBoard";
import RightPanel from "@/components/RightPanel.vue";
import { useVirtualScroll } from "@/composables/useVirtualScroll";
import { toRef } from "vue";
import type { Track } from "@/types/api";
import { TIME_ANNOUNCEMENT_SENTINEL, isTimeAnnouncement } from "@/types/api";

const player = usePlayerStore();
const stream = useStreamStore();
const playlistsStore = usePlaylistsStore();
const queue = useQueueStore();
const fb = useFileBrowserStore();
const sb = useSoundBoardStore();

const activeTab = ref<"queue" | "sounds">("queue");

const showSaveDialog = ref(false);
const saveName = ref("");
const saveDescription = ref("");

const streamStatus = computed(() => stream.status);

// ==== Cola AL AIRE: virtual scroll ====
const queueScroller = ref<HTMLElement | null>(null);
const { onScroll: onQueueScroll, totalHeight: qTotalHeight, offsetY: qOffset, visibleItems: qVisible } =
  useVirtualScroll<Track>(queueScroller, toRef(queue, "tracks"), 40, 6);

// ==== Drag state (dentro de la cola) ====
const draggingPath = ref<string | null>(null);
const dragOverIndex = ref<number | null>(null);
const dragOverEnd = ref(false);

function fileName(p: string): string {
  return p.split('/').pop() || p;
}

function fmt(sec: number): string {
  if (!sec || sec < 0) return "0:00";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

function fmtLong(sec: number): string {
  if (!sec || sec < 0) return "0s";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  if (h > 0) return `${h}h ${m}min`;
  if (m > 0) return `${m}min`;
  return `${Math.floor(sec)}s`;
}

const position = computed(() => player.position);
const remaining = computed(() => {
  const d = player.currentTrack?.duration || 0;
  return player.isPlaying && d ? fmt(Math.max(0, d - position.value)) : "--:--";
});
const barPct = computed(() => {
  const d = player.currentTrack?.duration || 0;
  if (d <= 0) return 0;
  return Math.min((position.value / d) * 100, 100);
});

// ==== Stats de cola ====
const currentQueueIndex = computed(() => {
  const current = player.currentTrack;
  if (!current) return -1;
  return queue.tracks.findIndex(t => t.path === current.path);
});

const totalRemainingSec = computed(() => {
  const tracks = queue.tracks;
  if (tracks.length === 0) return 0;
  const startIdx = currentQueueIndex.value >= 0 ? currentQueueIndex.value : 0;
  let total = 0;
  for (let i = startIdx; i < tracks.length; i++) {
    const d = tracks[i]?.duration;
    if (d && d > 0) total += d;
  }
  return total;
});

const nextTrackTitle = computed(() => {
  const tracks = queue.tracks;
  if (tracks.length === 0) return null;
  const current = player.currentTrack;
  if (!current) {
    return labelForTrack(tracks[0]);
  }
  const idx = tracks.findIndex(t => t.path === current.path);
  if (idx === -1) {
    return labelForTrack(tracks[0]);
  }
  const next = tracks[idx + 1];
  return next ? labelForTrack(next) : null;
});

function labelForTrack(t: Track | undefined): string {
  if (!t) return "";
  if (isTimeAnnouncement(t)) return "⏱ Locución horaria";
  return t.title || fileName(t.path);
}

// ==== Acciones ====
async function playFromQueueIndex(i: number) {
  const track = queue.tracks[i];
  if (!track) return;
  if (track.path === player.currentTrack?.path && player.isPlaying) return;
  const paths = queue.tracks.map(t => t.path);
  await player.setQueue(paths);
  player.playIndex(i);
}

function openSaveDialog() {
  saveName.value = `Lista ${new Date().toLocaleDateString()}`;
  saveDescription.value = "";
  showSaveDialog.value = true;
}

async function confirmSave() {
  if (!saveName.value.trim()) return;
  try {
    await queue.saveAsPlaylist(saveName.value, saveDescription.value || undefined);
    showSaveDialog.value = false;
    await playlistsStore.fetchAll();
  } catch (e) {
    console.error("save:", e);
  }
}

function cancelSave() {
  showSaveDialog.value = false;
}

// ==== Drag & drop dentro de la cola ====
function onQueueItemDragStart(e: DragEvent, track: Track) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData("application/x-queue-item", String(track.id));
  e.dataTransfer.setData("text/plain", track.path);
  e.dataTransfer.effectAllowed = "move";
  draggingPath.value = track.path;
}

function onQueueItemDragOver(e: DragEvent, index: number) {
  if (!e.dataTransfer) return;
  const hasFile = Array.from(e.dataTransfer.types).includes("text/plain");
  if (!hasFile) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = e.dataTransfer.types.includes("application/x-queue-item") ? "move" : "copy";
  // dragover se dispara muy seguido; no tocamos el counter acá.
  dragOverIndex.value = index;
  dragOverEnd.value = false;
}

function onQueueEndDragOver(e: DragEvent) {
  if (!e.dataTransfer) return;
  if (!Array.from(e.dataTransfer.types).includes("text/plain")) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = "copy";
  dragOverIndex.value = null;
  dragOverEnd.value = true;
}

function onQueueDrop(e: DragEvent) {
  e.preventDefault();
  const path = e.dataTransfer?.getData("text/plain");
  const queueItemId = e.dataTransfer?.getData("application/x-queue-item");
  const timeAnnouncement = e.dataTransfer?.getData("application/x-time-announcement");
  const insertAt = dragOverEnd.value
    ? queue.tracks.length
    : dragOverIndex.value ?? queue.tracks.length;

  if (queueItemId) {
    // Reordenar una fila existente dentro de la cola. `insertAt` es la
    // posición sobre la que se soltó; el backend se encarga del shift.
    const id = Number(queueItemId);
    const current = queue.tracks.findIndex(t => t.id === id);
    if (current < 0 || current === insertAt) return;
    queue.reorder(id, insertAt);
  } else if (timeAnnouncement) {
    // El botón "Anunciar hora" fue arrastrado a la cola: encola el item
    // virtual de locución. Cuando llegue su turno, el backend dispara
    // `play_time_announcement` (que suena en paralelo con ducking).
    queue.insertAt(TIME_ANNOUNCEMENT_SENTINEL, insertAt);
  } else if (path && path !== "__time_announcement__") {
    // Archivo del FileBrowser o sonido del RightPanel: insertar en la
    // posición. El backend desplaza lo existente.
    queue.insertAt(path, insertAt);
  }
  resetDrag();
}

// ==== Drag & drop: counter de entradas/salidas para evitar reset
//     falso del highlight al cruzar child elements dentro de la fila.
let queueDragCounter = 0;

function onQueueRowDragEnter(e: DragEvent, idx: number) {
  if (!e.dataTransfer) return;
  if (!Array.from(e.dataTransfer.types).includes("text/plain")) return;
  e.preventDefault();
  queueDragCounter++;
  dragOverIndex.value = idx;
  dragOverEnd.value = false;
}

function onQueueEndDragEnter(e: DragEvent) {
  if (!e.dataTransfer) return;
  if (!Array.from(e.dataTransfer.types).includes("text/plain")) return;
  e.preventDefault();
  queueDragCounter++;
  dragOverIndex.value = null;
  dragOverEnd.value = true;
}

function onQueueDragLeave(e: DragEvent) {
  // Solo limpiar el estado si el cursor realmente sale del contenedor
  // de la cola (no al cruzar entre filas o botones internos).
  const related = e.relatedTarget as Node | null;
  if (related && (e.currentTarget as Node).contains(related)) return;
  queueDragCounter = Math.max(0, queueDragCounter - 1);
  if (queueDragCounter === 0) {
    dragOverIndex.value = null;
    dragOverEnd.value = false;
  }
}

function resetDrag() {
  draggingPath.value = null;
  queueDragCounter = 0;
  dragOverIndex.value = null;
  dragOverEnd.value = false;
}

function removeAt(trackId: number) { queue.remove(trackId); }
function moveUp(index: number) {
  if (index === 0) return;
  const t = queue.tracks[index];
  if (t) queue.reorder(t.id, index - 1);
}
function moveDown(index: number) {
  if (index >= queue.tracks.length - 1) return;
  const t = queue.tracks[index];
  if (t) queue.reorder(t.id, index + 2);
}

const savedFlash = ref(false);
const editingLabel = ref<number | null>(null);
const editValue = ref("");
const listeningShortcut = ref<number | null>(null);

function startShortcutListen(index: number) {
  listeningShortcut.value = index;
  // timeout de seguridad: salir después de 5s
  setTimeout(() => {
    if (listeningShortcut.value === index) listeningShortcut.value = null;
  }, 5000);
}

function editLabel(index: number) {
  const b = sb.buttons[index];
  if (!b) return;
  editingLabel.value = index;
  editValue.value = b.label;
  // Focus input después del render
  nextTick(() => {
    const el = document.querySelector('.label-input-active');
    if (el instanceof HTMLInputElement) el.select();
  });
}

function commitLabel() {
  if (editingLabel.value !== null) {
    sb.setLabel(editingLabel.value, editValue.value);
    editingLabel.value = null;
    editValue.value = "";
  }
}

function onKeyDown(e: KeyboardEvent) {
  // Modo escucha: asignar shortcut
  if (listeningShortcut.value !== null) {
    if (e.key >= '1' && e.key <= '9') {
      const num = parseInt(e.key, 10);
      sb.setShortcut(listeningShortcut.value, num);
      listeningShortcut.value = null;
      e.preventDefault();
    } else if (e.key === 'Escape' || e.key === '0') {
      listeningShortcut.value = null;
      e.preventDefault();
    }
    return;
  }

  if (activeTab.value !== 'sounds') return;
  // 1-9 en teclado principal
  if (e.key >= '1' && e.key <= '9') {
    const num = parseInt(e.key, 10);
    const idx = sb.buttons.findIndex(b => b.shortcut === num);
    const btn = sb.buttons[idx];
    if (idx >= 0 && btn?.path) {
      sb.play(idx);
    }
  }
  // Escape: cerrar editor de label
  if (e.key === 'Escape' && editingLabel.value !== null) {
    commitLabel();
  }
  // Enter: confirmar label
  if (e.key === 'Enter' && editingLabel.value !== null) {
    commitLabel();
  }
}

async function saveSounds() {
  if (await sb.save()) {
    savedFlash.value = true;
    setTimeout(() => { savedFlash.value = false; }, 1800);
  }
}

function onSoundDragStart(e: DragEvent, path: string) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData("text/plain", path);
  e.dataTransfer.setData("application/x-sound-board", "1");
  e.dataTransfer.effectAllowed = "copy";
}

onMounted(async () => {
  await playlistsStore.fetchAll();
  await queue.refresh();
  await fb.restoreFromSettings();
  await fb.refresh();
  if (!sb.loaded) await sb.load();
  window.addEventListener("keydown", onKeyDown);
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeyDown);
});
</script>

<template>
  <div class="operador">
    <div class="content">
      <!-- Header: "EN VIVO" + PRÓXIMO + stats + acciones -->
      <header class="np-header">
        <div class="np-now-block">
          <div class="np-meta">
            <div class="np-indicator" :class="{ live: player.isPlaying }">
              <span class="np-dot"></span>
              <span>{{ player.isPlaying ? 'EN VIVO' : 'DETENIDO' }}</span>
            </div>
            <div class="np-stream" :class="{ ok: streamStatus === 'Connected', err: streamStatus !== 'Disconnected' && streamStatus !== 'Connecting' && streamStatus !== 'Connected' }">
              <span class="dot" :class="{ green: streamStatus === 'Connected', red: streamStatus !== 'Disconnected' && streamStatus !== 'Connecting' && streamStatus !== 'Connected' }"></span>
              {{ streamStatus === 'Connected' ? 'Transmitiendo' : streamStatus === 'Disconnected' ? 'Desconectado' : streamStatus === 'Connecting' ? 'Conectando' : 'Error' }}
            </div>
          </div>
          <div class="np-title" :title="player.currentTrack?.path || ''">
            {{ player.currentTrack?.title || 'Sin tema' }}
          </div>
          <div class="np-artist">
            {{ player.currentTrack?.path ? fileName(player.currentTrack.path) : '' }}
          </div>
          <div class="np-progress">
            <span class="np-time">{{ fmt(position) }}</span>
            <div class="progress-bar">
              <div class="progress-fill" :style="{ width: barPct + '%' }"></div>
            </div>
            <span class="np-time">{{ fmt(player.currentTrack?.duration || 0) }}</span>
          </div>
        </div>

        <div class="np-side">
          <div class="np-next-block">
            <div class="np-next-label">PRÓXIMO</div>
            <div v-if="nextTrackTitle" class="np-next-title" :title="nextTrackTitle">
              {{ nextTrackTitle }}
            </div>
            <div v-else class="np-next-empty">— fin de la cola —</div>
          </div>

          <div class="np-stats">
            <span class="stat"><b>{{ queue.tracks.length }}</b> en cola</span>
            <span class="stat-sep">·</span>
            <span class="stat"><b>{{ playlistsStore.playlists.length }}</b> en listas</span>
            <span class="stat-sep">·</span>
            <span class="stat"><b>{{ fmtLong(totalRemainingSec) }}</b> restantes</span>
          </div>

          <div class="np-actions">
            <button
              class="btn-uniform compact"
              :disabled="queue.tracks.length === 0"
              @click="queue.clear()"
              title="Vaciar la cola AL AIRE"
            >
              Vaciar
            </button>
            <button
              class="btn-uniform compact"
              :disabled="queue.tracks.length === 0"
              @click="openSaveDialog"
              title="Guardar la cola actual como una nueva lista reutilizable"
            >
              💾 Guardar
            </button>
          </div>
        </div>
      </header>

      <!-- Tabs: Cola AL AIRE / Sonidos y efectos -->
      <section class="queue-section">
        <div class="queue-tabs">
          <button
            class="queue-tab"
            :class="{ active: activeTab === 'queue' }"
            @click="activeTab = 'queue'"
          >Cola AL AIRE</button>
          <button
            class="queue-tab"
            :class="{ active: activeTab === 'sounds' }"
            @click="activeTab = 'sounds'"
          >Sonidos y efectos</button>
        </div>

        <!-- TAB: Cola AL AIRE -->
        <template v-if="activeTab === 'queue'">
          <div class="queue-header">
            <h2>Cola AL AIRE</h2>
            <span class="hint">{{ queue.tracks.length > 0 ? 'Arrastrá desde la izquierda o reordená' : 'Arrastrá temas desde el navegador' }}</span>
          </div>
          <div
            ref="queueScroller"
            class="queue-scroll"
            @scroll="onQueueScroll"
            @drop="onQueueDrop"
            @dragover.prevent
            @dragleave="onQueueDragLeave"
          >
            <div class="vlist-spacer" :style="{ height: qTotalHeight + 'px' }">
              <div :style="{ transform: `translateY(${qOffset}px)` }">
                <div
                  v-for="(track, idx) in qVisible"
                  :key="track.id"
                  class="qrow"
                  :class="{
                    'drop-target': dragOverIndex === idx,
                    'dragging': draggingPath === track.path,
                    'on-air': track.path === player.currentTrack?.path,
                    'past': currentQueueIndex >= 0 && idx < currentQueueIndex,
                    'time-item': isTimeAnnouncement(track),
                  }"
                  draggable="true"
                  @dragstart="onQueueItemDragStart($event, track)"
                  @dragenter="onQueueRowDragEnter($event, idx)"
                  @dragover="onQueueItemDragOver($event, idx)"
                  @dblclick="playFromQueueIndex(idx)"
                >
                  <span class="qpos">{{ idx + 1 }}</span>
                  <template v-if="isTimeAnnouncement(track)">
                    <span class="qtitle">⏱ Locución horaria</span>
                    <span class="qartist">anuncio de hora</span>
                    <span class="qnum">⏱</span>
                  </template>
                  <template v-else>
                    <span class="qtitle">
                      <span v-if="track.path === player.currentTrack?.path && player.isPlaying" class="onair-dot" />
                      {{ track.title || fileName(track.path) }}
                    </span>
                    <span class="qartist">{{ track.artist || '—' }}</span>
                    <span class="qnum">{{ track.duration ? Math.round(track.duration) + 's' : '—' }}</span>
                  </template>
                  <div class="qactions">
                    <button class="qbtn" :disabled="idx === 0" @click="moveUp(idx)" title="Subir">↑</button>
                    <button class="qbtn" :disabled="idx === queue.tracks.length - 1" @click="moveDown(idx)" title="Bajar">↓</button>
                    <button class="qbtn qbtn-del" @click="removeAt(track.id)" title="Quitar">✕</button>
                  </div>
                </div>
              </div>
            </div>
            <div
              class="queue-end-drop"
              :class="{ 'drop-target-end': dragOverEnd }"
              @dragenter="onQueueEndDragEnter($event)"
              @dragover="onQueueEndDragOver($event)"
            >
              <span v-if="!queue.tracks.length && !dragOverEnd">La cola está vacía</span>
              <span v-else-if="dragOverEnd">Soltar aquí</span>
              <span v-else>Soltar al final ↓</span>
            </div>
          </div>
        </template>

        <!-- TAB: Sonidos y efectos -->
        <template v-if="activeTab === 'sounds'">
          <div class="queue-header">
            <h2>Sonidos y efectos</h2>
            <button
              class="btn-uniform compact"
              :disabled="sb.saving"
              @click="saveSounds()"
            >💾 Guardar</button>
          </div>
          <div class="sounds-scroll">
            <div class="soundpad">
              <div
                v-for="(b, i) in sb.buttons"
                :key="i"
                class="spad-card"
                :class="{ filled: b.path, 'has-shortcut': b.shortcut > 0, listening: listeningShortcut === i }"
                :tabindex="b.path ? 0 : -1"
                :title="b.path ? `${b.label}\nClick: reproducir\nClick der.: asignar atajo` : 'Vacío — click para elegir archivo'"
                @click="b.path ? sb.play(i) : sb.pickFile(i)"
                @contextmenu.prevent="startShortcutListen(i)"
                draggable="true"
                @dragstart="b.path ? onSoundDragStart($event, b.path) : undefined"
              >
                <div class="spad-label">{{ b.label }}</div>
                <div class="spad-path">{{ b.path ? fileName(b.path) : '➕ Asignar' }}</div>
                <div class="spad-shortcut" v-if="b.shortcut > 0">{{ b.shortcut }}</div>
                <button class="spad-clear" @click.stop="sb.clearSlot(i)" :disabled="!b.path" title="Quitar">✕</button>
                <div class="spad-actions">
                  <button class="spad-act" @click.stop="sb.pickFile(i)" title="Cambiar archivo">📁</button>
                  <button
                    class="spad-act"
                    :class="{ listening: listeningShortcut === i }"
                    @click.stop="startShortcutListen(i)"
                    :title="listeningShortcut === i ? 'Presioná 1-9…' : 'Asignar atajo de teclado (1-9)'"
                  >{{ listeningShortcut === i ? '⌨️?' : '⌨️' }}</button>
                  <button class="spad-act" @click.stop="editLabel(i)" title="Editar nombre">✏️</button>
                </div>
              </div>
            </div>
            <div v-if="savedFlash" class="sounds-flash ok">✓ Guardado</div>
            <div v-if="sb.lastError" class="sounds-flash err">✕ {{ sb.lastError }}</div>
          </div>

          <!-- Editor inline de label -->
          <div v-if="editingLabel !== null" class="label-edit-bar">
            <input
              class="label-edit-input label-input-active"
              v-model="editValue"
              @keydown.enter="commitLabel"
              @keydown.escape="editingLabel = null"
              @blur="commitLabel"
            />
            <button class="btn-uniform compact" @click="commitLabel">✓</button>
            <button class="btn-uniform compact danger" @click="editingLabel = null">✕</button>
          </div>
        </template>
      </section>
    </div>

    <!-- Modal guardar cola -->
    <div v-if="showSaveDialog" class="modal-overlay" @click.self="cancelSave">
      <div class="modal">
        <h3>Guardar cola como lista</h3>
        <p class="modal-desc">La cola actual tiene {{ queue.count }} temas. Se guardarán como una nueva lista reutilizable.</p>
        <label>Nombre
          <input v-model="saveName" placeholder="Ej: Tarde del viernes" @keyup.enter="confirmSave" />
        </label>
        <label>Descripción (opcional)
          <input v-model="saveDescription" placeholder="Ej: Bloque musical 18-20hs" @keyup.enter="confirmSave" />
        </label>
        <div class="modal-actions">
          <button class="btn-uniform danger" @click="cancelSave">Cancelar</button>
          <button class="btn-uniform" :disabled="!saveName.trim()" @click="confirmSave">Guardar</button>
        </div>
      </div>
    </div>

    <RightPanel />
  </div>
</template>

<style scoped>
.operador {
  display: flex;
  gap: 0.75rem;
  height: 100%;
  min-height: 0;
  animation: fadeUp 0.3s ease-out;
}

.content {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  min-width: 0;
  min-height: 0;
}

/* ==== HEADER (EN VIVO + PRÓXIMO + stats) ==== */
.np-header {
  display: grid;
  grid-template-columns: 1fr 280px;
  gap: 0.85rem;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 0.9rem 1.1rem;
  flex-shrink: 0;
}

.np-now-block { display: flex; flex-direction: column; gap: 0.3rem; min-width: 0; }

.np-meta { display: flex; align-items: center; gap: 0.85rem; }
.np-indicator {
  display: flex; align-items: center; gap: 0.35rem;
  font-size: 0.62rem; font-weight: 700;
  text-transform: uppercase; letter-spacing: 0.12em;
  color: var(--text-muted);
}
.np-indicator.live { color: var(--green); }
.np-dot {
  width: 6px; height: 6px; border-radius: 50%; background: currentColor;
}
.np-indicator.live .np-dot {
  background: var(--green);
  box-shadow: 0 0 8px rgba(16, 185, 129, 0.5);
  animation: pulse 1.5s ease-in-out infinite;
}
.np-stream {
  display: flex; align-items: center; gap: 0.3rem;
  font-size: 0.6rem; color: var(--text-muted);
}
.np-stream.ok { color: var(--green); }
.np-stream.err { color: var(--red); }
.dot { width: 5px; height: 5px; border-radius: 50%; background: currentColor; }
@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.3; } }

.np-title {
  font-size: 1.4rem; font-weight: 600; color: var(--text-primary);
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  line-height: 1.15;
}
.np-artist {
  font-size: 0.78rem; color: var(--text-muted);
  font-family: var(--font-mono);
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}

.np-progress {
  display: flex; align-items: center; gap: 0.45rem; margin-top: 0.4rem;
}
.np-time {
  font-size: 0.7rem; color: var(--text-muted);
  font-family: var(--font-mono); font-variant-numeric: tabular-nums;
  min-width: 2.5rem;
}
.progress-bar {
  flex: 1; height: 4px; background: var(--bg-hover); border-radius: 2px; overflow: hidden;
}
.progress-fill {
  height: 100%;
  background: linear-gradient(90deg, var(--amber-deep), var(--amber));
  border-radius: 2px;
  transition: width 0.3s ease;
}

/* ==== Side del header: PRÓXIMO + stats + acciones ==== */
.np-side {
  display: flex;
  flex-direction: column;
  gap: 0.55rem;
  padding-left: 0.85rem;
  border-left: 1px solid var(--border);
  min-width: 0;
}
.np-next-block {
  display: flex; flex-direction: column; gap: 0.2rem;
  min-width: 0;
}
.np-next-label {
  font-size: 0.55rem; font-weight: 700; letter-spacing: 0.15em;
  color: var(--text-muted); text-transform: uppercase;
}
.np-next-title {
  font-size: 1.05rem; font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  line-height: 1.2;
}
.np-next-empty { font-size: 0.82rem; color: var(--text-muted); font-style: italic; }

.np-stats {
  display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem;
  font-size: 0.7rem; color: var(--text-muted);
  font-family: var(--font-mono);
}
.np-stats .stat b { color: var(--amber); font-weight: 700; font-variant-numeric: tabular-nums; }
.np-stats .stat-sep { opacity: 0.4; }

.np-actions { display: flex; gap: 0.35rem; flex-wrap: wrap; }

/* ==== Cola AL AIRE full-width ==== */
.queue-section {
  flex: 1;
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  overflow: hidden;
  min-height: 0;
}
.queue-header {
  display: flex; justify-content: space-between; align-items: center;
  padding: 0.55rem 0.9rem;
  border-bottom: 1px solid var(--border);
  background: var(--bg-surface);
  flex-shrink: 0;
}
.queue-header h2 { margin: 0; font-size: 0.8rem; }
.queue-header .hint {
  font-size: 0.7rem; color: var(--text-muted); font-style: italic;
}

.queue-scroll {
  flex: 1;
  overflow: auto;
  position: relative;
  min-height: 0;
}
.vlist-spacer { position: relative; }

.qrow {
  display: grid;
  grid-template-columns: 32px minmax(200px, 2fr) minmax(120px, 1fr) 70px auto;
  align-items: center;
  gap: 0.5rem;
  padding: 0.4rem 0.9rem;
  border-bottom: 1px solid var(--border);
  font-size: 0.82rem;
  color: var(--text-secondary);
  cursor: grab;
  user-select: none;
  position: relative;
  transition: background 0.1s;
}
.qrow:hover { background: var(--bg-hover); }
.qrow:active { cursor: grabbing; }
.qrow.dragging { opacity: 0.4; }
.qrow.drop-target {
  background: var(--amber-dim);
  box-shadow: inset 0 2px 0 var(--amber);
}
.qrow.on-air {
  background: rgba(245, 158, 11, 0.08);
  border-left: 3px solid var(--amber);
  padding-left: calc(0.9rem - 3px);
  color: var(--text-primary);
}


@keyframes onair-pulse {
  0%, 100% { opacity: 1; transform: scale(1); }
  50% { opacity: 0.7; transform: scale(1.05); }
}

.onair-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--green);
  margin-right: 0.35rem;
  flex-shrink: 0;
  vertical-align: middle;
  animation: onair-dot-blink 1s ease-in-out infinite;
}

@keyframes onair-dot-blink {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.2; }
}

.qrow.past { opacity: 0.4; }
.qrow.time-item {
  background: rgba(245, 158, 11, 0.06);
  border-left: 2px solid var(--amber);
  padding-left: calc(0.9rem - 2px);
}
.qrow.time-item .qtitle { color: var(--amber); font-weight: 600; }
.qrow.time-item .qnum { color: var(--amber); font-size: 1rem; }

.qpos {
  font-family: var(--font-mono);
  font-size: 0.72rem; color: var(--text-muted);
  text-align: right; font-variant-numeric: tabular-nums;
}
.qtitle { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.qartist { color: var(--text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.qnum { text-align: right; color: var(--text-muted); font-family: var(--font-mono); font-size: 0.75rem; }
.qactions { display: flex; gap: 0.15rem; opacity: 0; transition: opacity 0.12s; }
.qrow:hover .qactions, .qrow.on-air .qactions { opacity: 1; }
.qbtn {
  background: none;
  border: 1px solid var(--border);
  color: var(--text-muted);
  font-size: 0.7rem; padding: 0.15rem 0.35rem;
  border-radius: 3px; cursor: pointer; line-height: 1; min-width: 1.5rem;
}
.qbtn:hover:not(:disabled) { border-color: var(--amber); color: var(--amber); }
.qbtn:disabled { opacity: 0.3; cursor: default; }
.qbtn-del:hover:not(:disabled) {
  border-color: var(--red); color: var(--red);
  background: rgba(239, 68, 68, 0.1);
}

.queue-end-drop {
  padding: 0.7rem 0.9rem;
  border-top: 1px dashed var(--border);
  text-align: center;
  font-size: 0.72rem;
  color: var(--text-muted);
  font-style: italic;
  min-height: 2.5rem;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: all 0.12s;
}
.queue-end-drop.drop-target-end {
  background: var(--amber-dim);
  color: var(--amber);
  border-top-color: var(--amber);
  font-style: normal;
  font-weight: 600;
}

/* ==== Tabs ==== */
.queue-tabs {
  display: flex;
  gap: 0;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}
.queue-tab {
  flex: 1;
  padding: 0.5rem 0.9rem;
  border: none;
  background: var(--bg-surface);
  color: var(--text-muted);
  font-size: 0.68rem;
  font-weight: 700;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  cursor: pointer;
  border-bottom: 2px solid transparent;
  transition: all 0.12s;
  font-family: inherit;
}
.queue-tab:hover { color: var(--text-primary); background: var(--bg-hover); }
.queue-tab.active {
  color: var(--amber);
  border-bottom-color: var(--amber);
  background: var(--bg-elevated);
}

/* ==== Sonidos (tab) — cards tipo botón ==== */
.sounds-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 0.5rem;
  min-height: 0;
}

.soundpad {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  gap: 0.5rem;
}

.spad-card {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 0.2rem;
  padding: 0.8rem 0.5rem;
  border-radius: var(--radius);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  cursor: pointer;
  user-select: none;
  transition: all 0.12s;
  min-height: 80px;
  text-align: center;
  outline: none;
}
.spad-card:focus-visible { outline: 2px solid var(--amber); outline-offset: 2px; }
.spad-card:hover { background: var(--bg-hover); border-color: var(--text-muted); transform: translateY(-1px); }
.spad-card:active { transform: translateY(0); }
.spad-card.filled { background: rgba(245, 158, 11, 0.06); border-color: rgba(245, 158, 11, 0.2); }
.spad-card.filled:hover { border-color: var(--amber); }
.spad-card.has-shortcut { border-color: var(--amber); border-width: 2px; }
.spad-card.listening { border-color: #60a5fa !important; border-width: 2px; box-shadow: 0 0 8px rgba(96, 165, 250, 0.4); }
.spad-act.listening { background: rgba(96, 165, 250, 0.2); border-color: #60a5fa; color: #60a5fa; }

.spad-label {
  font-size: 0.8rem;
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.2;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.spad-path {
  font-size: 0.6rem;
  color: var(--text-muted);
  font-family: var(--font-mono);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.spad-card.filled .spad-path { color: var(--amber); font-style: italic; }

.spad-shortcut {
  position: absolute;
  top: 0.25rem;
  right: 0.25rem;
  width: 20px;
  height: 20px;
  border-radius: 4px;
  background: var(--amber);
  color: #000;
  font-size: 0.65rem;
  font-weight: 700;
  font-family: var(--font-mono);
  display: flex;
  align-items: center;
  justify-content: center;
  line-height: 1;
}

.spad-clear {
  position: absolute;
  top: 0.2rem;
  left: 0.2rem;
  background: none;
  border: none;
  color: var(--text-muted);
  font-size: 0.7rem;
  padding: 0.1rem 0.25rem;
  border-radius: 3px;
  cursor: pointer;
  opacity: 0;
  transition: opacity 0.12s;
  line-height: 1;
}
.spad-card:hover .spad-clear { opacity: 1; }
.spad-clear:hover { color: var(--red); background: rgba(239, 68, 68, 0.1); }
.spad-clear:disabled { opacity: 0 !important; }

.spad-actions {
  display: flex;
  gap: 0.2rem;
  opacity: 0;
  transition: opacity 0.12s;
  margin-top: 0.2rem;
}
.spad-card:hover .spad-actions { opacity: 1; }

.spad-act {
  background: var(--bg-hover);
  border: 1px solid var(--border);
  color: var(--text-muted);
  font-size: 0.6rem;
  padding: 0.1rem 0.3rem;
  border-radius: 3px;
  cursor: pointer;
  line-height: 1.4;
  transition: all 0.08s;
}
.spad-act:hover { border-color: var(--text-muted); color: var(--text-primary); }

.sounds-flash {
  font-size: 0.7rem;
  font-family: var(--font-mono);
  padding: 0.2rem 0.4rem;
  border-radius: 3px;
  text-align: center;
  margin-top: 0.5rem;
}
.sounds-flash.ok { color: var(--green); background: rgba(16, 185, 129, 0.08); }
.sounds-flash.err { color: var(--red); background: rgba(239, 68, 68, 0.08); }

.label-edit-bar {
  display: flex;
  gap: 0.35rem;
  padding: 0.4rem 0.5rem;
  border-top: 1px solid var(--border);
  background: var(--bg-surface);
  flex-shrink: 0;
  align-items: center;
}
.label-edit-input {
  flex: 1;
  background: var(--bg-elevated);
  border: 1px solid var(--amber);
  border-radius: 4px;
  padding: 0.35rem 0.5rem;
  color: var(--text-primary);
  font-size: 0.8rem;
  font-family: inherit;
  outline: none;
}

/* ==== Modal ==== */
.modal-overlay {
  position: fixed; inset: 0;
  background: rgba(0, 0, 0, 0.55);
  display: flex; align-items: center; justify-content: center;
  z-index: 1000;
  backdrop-filter: blur(2px);
}
.modal {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 1.25rem;
  min-width: 360px; max-width: 480px;
  display: flex; flex-direction: column; gap: 0.7rem;
}
.modal h3 { margin: 0; }
.modal-desc { color: var(--text-muted); font-size: 0.8rem; margin: 0; }
.modal-actions { display: flex; justify-content: flex-end; gap: 0.5rem; margin-top: 0.4rem; }

/* ==== Responsive ==== */
@media (max-width: 1100px) {
  .np-header { grid-template-columns: 1fr; }
  .np-side {
    padding-left: 0;
    padding-top: 0.6rem;
    border-left: none;
    border-top: 1px solid var(--border);
  }
  /* Apilar right panel debajo del centro en pantallas chicas */
  .operador { flex-wrap: wrap; }
  .operador > :nth-child(2) { width: 100%; }
  .content { width: 100%; order: -1; }
}
</style>
