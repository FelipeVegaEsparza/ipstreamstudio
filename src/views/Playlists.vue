<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { usePlayerStore } from "@/stores/player";
import { usePlaylistsStore } from "@/stores/playlists";
import { usePlaylistStore } from "@/stores/playlist";
import { useQueueStore } from "@/stores/queue";
import type { Track } from "@/types/api";

const player = usePlayerStore();
const playlistsStore = usePlaylistsStore();
const playlistStore = usePlaylistStore();
const queue = useQueueStore();

const selectedId = ref<number | null>(null);
const newName = ref("");
const newDescription = ref("");
const showSaveDialog = ref(false);
const saveName = ref("");
const saveDescription = ref("");

const dragOverId = ref<number | null>(null);

// ==== Drag & drop de filas dentro de la playlist ====
const draggingTrackId = ref<number | null>(null);
const dragOverRowIndex = ref<number | null>(null);
let rowDragCounter = 0;

function fileName(p: string): string {
  return p.split('/').pop() || p;
}

async function create() {
  if (!newName.value.trim()) return;
  try {
    const id = await invoke<number>("create_playlist", {
      name: newName.value,
      description: newDescription.value || null,
    });
    newName.value = "";
    newDescription.value = "";
    await playlistsStore.fetchAll();
    await selectPlaylist(id);
  } catch (e) {
    console.error("create:", e);
  }
}

async function selectPlaylist(id: number) {
  selectedId.value = id;
  await playlistStore.load(id);
}

async function deletePlaylist(id: number) {
  if (!confirm("¿Eliminar esta lista?")) return;
  if (selectedId.value === id) {
    selectedId.value = null;
    await playlistStore.clearDetail();
  }
  await invoke("delete_playlist", { id });
  await playlistsStore.fetchAll();
}

async function playPlaylist() {
  if (!selectedId.value || playlistStore.tracks.length === 0) return;
  const first = playlistStore.tracks[0];
  if (!first) return;
  const paths = playlistStore.tracks.map(t => t.path);
  await player.setQueue(paths);
  player.playIndex(0);
}

function playPlaylistIntoAir(appendMode: "append" | "replace") {
  if (!selectedId.value) return;
  if (appendMode === "replace") {
    queue.replaceWithPlaylist(selectedId.value);
  } else {
    queue.loadPlaylist(selectedId.value);
  }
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

// ==== Drag & drop desde el FileBrowser ====
// Usamos un counter de entradas/salidas para que `dragleave` no se dispare
// falsamente cuando el cursor cruza child elements dentro del item.
let dragCounter = 0;

function onPlItemDragOver(e: DragEvent, id: number) {
  if (!e.dataTransfer) return;
  if (Array.from(e.dataTransfer.types).includes("text/plain")) {
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
    if (dragOverId.value !== id) dragOverId.value = id;
  }
}

function onPlItemDragEnter(e: DragEvent, id: number) {
  if (!e.dataTransfer) return;
  if (Array.from(e.dataTransfer.types).includes("text/plain")) {
    dragCounter++;
    dragOverId.value = id;
  }
}

function onPlItemDragLeave(e: DragEvent) {
  if (!e.dataTransfer) return;
  dragCounter = Math.max(0, dragCounter - 1);
  if (dragCounter === 0) dragOverId.value = null;
}

function onPlItemDragEnd() {
  dragCounter = 0;
  dragOverId.value = null;
}

// ==== Drag & drop filas de la playlist (reordenar) ====
function onRowDragStart(e: DragEvent, trackId: number) {
  if (!e.dataTransfer) return;
  draggingTrackId.value = trackId;
  e.dataTransfer.setData("application/x-playlist-row", String(trackId));
  e.dataTransfer.effectAllowed = "move";
  rowDragCounter = 0;
  dragOverRowIndex.value = null;
}

function onRowDragOver(e: DragEvent, idx: number) {
  if (draggingTrackId.value === null) return;
  if (!e.dataTransfer) return;
  if (Array.from(e.dataTransfer.types).includes("application/x-playlist-row")) {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    dragOverRowIndex.value = idx;
  }
}

function onRowDragEnter(e: DragEvent, idx: number) {
  if (draggingTrackId.value === null) return;
  if (!e.dataTransfer) return;
  if (Array.from(e.dataTransfer.types).includes("application/x-playlist-row")) {
    e.preventDefault();
    rowDragCounter++;
    dragOverRowIndex.value = idx;
  }
}

function onRowDragLeave() {
  rowDragCounter = Math.max(0, rowDragCounter - 1);
  if (rowDragCounter === 0) dragOverRowIndex.value = null;
}

async function onRowDrop(e: DragEvent, idx: number) {
  e.preventDefault();
  const tid = draggingTrackId.value;
  draggingTrackId.value = null;
  dragOverRowIndex.value = null;
  rowDragCounter = 0;
  if (tid === null) return;
  const fromIdx = playlistStore.tracks.findIndex(t => t.id === tid);
  if (fromIdx < 0) return;
  // `idx` es la fila sobre la que se soltó. La movida se inserta "antes" de
  // esa fila: si soltás sobre tu propia fila, no hay cambio. En cualquier
  // otro caso, el backend hace el shift (los tracks entre from y target
  // se desplazan en ±1).
  if (fromIdx === idx) return;
  await playlistStore.reorder(tid, idx);
}

function onRowDragEnd() {
  draggingTrackId.value = null;
  dragOverRowIndex.value = null;
  rowDragCounter = 0;
}

// Drop al final de la lista
function onEndDragOver(e: DragEvent) {
  if (draggingTrackId.value === null) return;
  if (!e.dataTransfer) return;
  if (Array.from(e.dataTransfer.types).includes("application/x-playlist-row")) {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
  }
}

async function onEndDrop(e: DragEvent) {
  e.preventDefault();
  const tid = draggingTrackId.value;
  draggingTrackId.value = null;
  dragOverRowIndex.value = null;
  rowDragCounter = 0;
  if (tid === null) return;
  const fromIdx = playlistStore.tracks.findIndex(t => t.id === tid);
  const lastIdx = playlistStore.tracks.length - 1;
  if (fromIdx < 0 || fromIdx === lastIdx) return;
  await playlistStore.reorder(tid, lastIdx);
}

async function onPlItemDrop(e: DragEvent, id: number) {
  e.preventDefault();
  dragOverId.value = null;
  const path = e.dataTransfer?.getData("text/plain");
  if (!path) return;

  // Si la lista destino es la AL AIRE, no permitir (es de sólo lectura).
  const dest = playlistsStore.playlists.find(p => p.id === id);
  if (dest?.is_on_air) return;

  // Seleccionar la lista destino y agregar el path.
  selectedId.value = id;
  await playlistStore.load(id);
  await playlistStore.appendPaths([path]);
  // Refrescar la lista de playlists (por si el backend cambió contadores).
  await playlistsStore.fetchAll();
}

onMounted(async () => {
  await playlistsStore.fetchAll();
});
</script>

<template>
  <div class="playlists-page">
    <div class="page-header">
      <h1>Listas guardadas</h1>
      <div class="header-info">
        La cola <b>AL AIRE</b> es la que suena ahora. Las listas de esta vista son plantillas reutilizables.
        Arrastrá archivos del navegador izquierdo a una lista para poblarla.
      </div>
    </div>

    <div class="playlists-grid">
      <aside class="pl-side">
        <h2>Mis listas</h2>
        <div class="create-row">
          <input v-model="newName" placeholder="Nombre..." @keyup.enter="create" />
        </div>
        <div class="create-row">
          <input v-model="newDescription" placeholder="Descripción (opcional)" @keyup.enter="create" />
        </div>
        <button class="btn-uniform create-btn" :disabled="!newName.trim()" @click="create">
          + Crear lista
        </button>

        <div class="pl-list">
          <div
            v-for="pl in playlistsStore.playlists"
            :key="pl.id"
            class="pl-item"
            :class="{
              active: pl.id === selectedId,
              'on-air': pl.is_on_air,
              'drop-target': dragOverId === pl.id,
            }"
            @click="!pl.is_on_air && selectPlaylist(pl.id)"
            @dragenter="onPlItemDragEnter($event, pl.id)"
            @dragover="onPlItemDragOver($event, pl.id)"
            @dragleave="onPlItemDragLeave"
            @drop="onPlItemDrop($event, pl.id)"
            @dragend="onPlItemDragEnd"
          >
            <div class="pl-info">
              <span class="pl-name">{{ pl.name }}</span>
              <span v-if="pl.is_on_air" class="on-air-badge">AL AIRE</span>
            </div>
            <span class="pl-desc">{{ pl.description || '—' }}</span>
            <button v-if="!pl.is_on_air" class="pl-del" @click.stop="deletePlaylist(pl.id)">✕</button>
          </div>
          <div v-if="playlistsStore.playlists.length === 0" class="empty-state" style="padding: 1rem 0; text-align: left">
            Aún no hay listas. Creá una con el campo de arriba.
          </div>
        </div>
      </aside>

      <div class="pl-main">
        <div v-if="!selectedId" class="empty-state" style="padding: 2rem">
          Seleccioná una lista de la izquierda, o arrastrá un archivo del navegador.
        </div>
        <template v-else>
          <div class="pl-header">
            <div>
              <h2>{{ playlistsStore.playlists.find(p => p.id === selectedId)?.name }}</h2>
              <p class="pl-meta">{{ playlistStore.tracks.length }} temas</p>
            </div>
            <div class="pl-actions">
              <button
                class="btn-uniform"
                :disabled="playlistStore.tracks.length === 0"
                @click="playPlaylist"
                title="Reproducir inmediatamente"
              >
                ▶ Reproducir ya
              </button>
              <button
                class="btn-uniform compact"
                :disabled="playlistStore.tracks.length === 0"
                @click="playPlaylistIntoAir('append')"
                title="Agregar al final de la cola actual"
              >
                + Agregar a la cola
              </button>
              <button
                class="btn-uniform compact"
                :disabled="playlistStore.tracks.length === 0"
                @click="playPlaylistIntoAir('replace')"
                title="Reemplazar la cola actual con esta lista"
              >
                ⇄ Reemplazar cola
              </button>
            </div>
          </div>
          <div class="table-wrap" style="margin-top: 0.8rem">
            <table v-if="playlistStore.tracks.length > 0">
              <thead>
                <tr>
                  <th>#</th>
                  <th>Título</th>
                  <th>Artista</th>
                  <th class="r">Duración</th>
                  <th class="c">Formato</th>
                  <th class="c"></th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="(t, i) in playlistStore.tracks"
                  :key="t.id"
                  class="pl-row"
                  :class="{
                    dragging: draggingTrackId === t.id,
                    'drop-target-row': dragOverRowIndex === i,
                  }"
                  draggable="true"
                  @dragstart="onRowDragStart($event, t.id)"
                  @dragenter="onRowDragEnter($event, i)"
                  @dragover="onRowDragOver($event, i)"
                  @dragleave="onRowDragLeave"
                  @drop="onRowDrop($event, i)"
                  @dragend="onRowDragEnd"
                >
                  <td class="pos">
                    <span class="drag-handle" title="Arrastrar para reordenar">⋮⋮</span>
                    {{ i + 1 }}
                  </td>
                  <td>{{ t.title || fileName(t.path) }}</td>
                  <td style="color: var(--text-muted)">{{ t.artist || '—' }}</td>
                  <td class="r">{{ t.duration ? Math.round(t.duration) + 's' : '—' }}</td>
                  <td class="c">{{ t.file_format }}</td>
                  <td class="c">
                    <button
                      class="row-del"
                      title="Quitar de la lista"
                      @click.stop="playlistStore.remove(t.id)"
                    >✕</button>
                  </td>
                </tr>
              </tbody>
            </table>
            <div
              v-if="playlistStore.tracks.length > 0"
              class="row-end-drop"
              :class="{ 'drop-target-end': dragOverRowIndex === playlistStore.tracks.length }"
              @dragover="onEndDragOver"
              @drop="onEndDrop"
            >↓ Soltar al final</div>
            <div v-if="playlistStore.tracks.length === 0" class="empty-state">Esta lista está vacía. Arrastrá archivos del navegador izquierdo.</div>
          </div>
        </template>
      </div>
    </div>

    <!-- Modal para guardar la cola como lista -->
    <div v-if="showSaveDialog" class="modal-overlay" @click.self="cancelSave">
      <div class="modal">
        <h3>Guardar cola como lista</h3>
        <p class="modal-desc">La cola actual tiene {{ queue.count }} temas. Se guardarán como una nueva lista reutilizable.</p>
        <label>Nombre
          <input v-model="saveName" placeholder="Ej: Tarde del viernes" />
        </label>
        <label>Descripción (opcional)
          <input v-model="saveDescription" placeholder="Ej: Bloque musical 18-20hs" />
        </label>
        <div class="modal-actions">
          <button class="btn-uniform danger" @click="cancelSave">Cancelar</button>
          <button class="btn-uniform" :disabled="!saveName.trim()" @click="confirmSave">Guardar</button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.playlists-page {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  animation: fadeUp 0.3s ease-out;
}

.page-header { margin-bottom: 1rem; }
.page-header h1 { margin-bottom: 0.3rem; }
.header-info {
  color: var(--text-muted);
  font-size: 0.78rem;
}
.header-info b { color: var(--amber); }

.playlists-grid {
  display: grid;
  grid-template-columns: 280px 1fr;
  gap: 0.85rem;
  flex: 1;
  min-height: 0;
}

.pl-side {
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 0.85rem;
  min-height: 0;
}
.pl-side h2 { margin: 0 0 0.6rem 0; }

.create-row { display: flex; gap: 0.35rem; margin-bottom: 0.35rem; }
.create-row input { flex: 1; min-width: 0; }
.create-btn { margin-bottom: 0.75rem; padding: 0.4rem 0.7rem; font-size: 0.78rem; }

.pl-list { display: flex; flex-direction: column; gap: 1px; overflow-y: auto; flex: 1; }
.pl-item {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
  padding: 0.5rem 0.6rem;
  border-radius: 6px;
  cursor: pointer;
  transition: background 0.12s, box-shadow 0.12s;
  position: relative;
}
.pl-item:hover, .pl-item.active { background: var(--bg-hover); }
.pl-item.active { border-left: 2px solid var(--amber); }
.pl-item.on-air { opacity: 0.65; cursor: not-allowed; background: var(--amber-dim); border-left: 2px solid var(--amber); }
.pl-item.drop-target { background: rgba(245, 158, 11, 0.12); box-shadow: inset 0 0 0 1px var(--amber); }
.pl-info {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 0.5rem;
}
.pl-name {
  font-size: 0.85rem;
  font-weight: 500;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  flex: 1;
}
.on-air-badge {
  font-size: 0.6rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  background: var(--amber);
  color: #000;
  padding: 0.05rem 0.35rem;
  border-radius: 3px;
}
.pl-desc {
  font-size: 0.7rem;
  color: var(--text-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.pl-del {
  position: absolute;
  top: 0.4rem;
  right: 0.4rem;
  background: none;
  border: none;
  color: var(--text-muted);
  font-size: 0.7rem;
  padding: 0.1rem 0.3rem;
  border-radius: 3px;
  opacity: 0;
  cursor: pointer;
}
.pl-item:hover .pl-del { opacity: 1; }
.pl-del:hover { color: var(--red); background: rgba(239,68,68,0.1); }

.pl-main { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
.pl-header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 1rem;
  flex-wrap: wrap;
}
.pl-header h2 { margin: 0 0 0.2rem 0; font-size: 1.1rem; }
.pl-meta { font-size: 0.75rem; color: var(--text-muted); margin: 0; }
.pl-actions { display: flex; gap: 0.4rem; flex-wrap: wrap; }

.table-wrap { flex: 1; overflow: auto; }
.r { text-align: right; color: var(--text-muted); font-size: 0.78rem; }
.c { text-align: center; color: var(--text-muted); font-size: 0.75rem; }
.pos { color: var(--text-muted); font-family: var(--font-mono); font-size: 0.78rem; width: 56px; }

.pl-row { transition: background 0.1s; }
.pl-row.dragging { opacity: 0.4; }
.pl-row.drop-target-row {
  box-shadow: inset 0 2px 0 0 var(--amber);
  background: rgba(245, 158, 11, 0.06);
}
.drag-handle {
  display: inline-block;
  color: var(--text-muted);
  margin-right: 0.3rem;
  cursor: grab;
  user-select: none;
}
.drag-handle:active { cursor: grabbing; }
.pl-row:hover .drag-handle { color: var(--amber); }
.row-del {
  background: none;
  border: 1px solid transparent;
  color: var(--text-muted);
  font-size: 0.8rem;
  padding: 0.1rem 0.45rem;
  border-radius: 3px;
  cursor: pointer;
  line-height: 1;
  opacity: 0;
  transition: all 0.12s;
}
.pl-row:hover .row-del,
.pl-row:focus-within .row-del { opacity: 1; }
.row-del:hover {
  color: var(--red);
  border-color: var(--red);
  background: rgba(239, 68, 68, 0.08);
}

.row-end-drop {
  text-align: center;
  font-size: 0.7rem;
  color: var(--text-muted);
  padding: 0.45rem;
  margin-top: 0.3rem;
  border: 1px dashed var(--border);
  border-radius: 4px;
  transition: all 0.12s;
}
.row-end-drop.drop-target-end {
  border-color: var(--amber);
  color: var(--amber);
  background: rgba(245, 158, 11, 0.06);
}

/* Modal */
.modal-overlay {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.55);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000;
  backdrop-filter: blur(2px);
}
.modal {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 1.25rem;
  min-width: 360px;
  max-width: 480px;
  display: flex;
  flex-direction: column;
  gap: 0.7rem;
}
.modal h3 { margin: 0; }
.modal-desc { color: var(--text-muted); font-size: 0.8rem; margin: 0; }
.modal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 0.4rem;
}
</style>
