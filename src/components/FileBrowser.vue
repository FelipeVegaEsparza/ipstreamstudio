<script setup lang="ts">
import { onMounted } from "vue";
import { useFileBrowserStore } from "@/stores/fileBrowser";
import { usePlayerStore } from "@/stores/player";

const fb = useFileBrowserStore();
const player = usePlayerStore();

function fileName(p: string): string {
  return p.split('/').pop() || p;
}

function onClickEntry(entry: { name: string; path: string; is_dir: boolean; is_audio: boolean }) {
  if (entry.is_dir) {
    fb.navigateTo(entry.path);
  } else if (entry.is_audio) {
    player.play(entry.path);
  }
}

function onDragStart(e: DragEvent, path: string) {
  if (e.dataTransfer) {
    e.dataTransfer.setData("text/plain", path);
    e.dataTransfer.effectAllowed = "copy";
  }
}

function shortPath(p: string): string {
  const marker = String.fromCharCode(126);
  return p.replace(new RegExp("^/home/[^/]+"), marker);
}

onMounted(async () => {
  if (fb.entries.length === 0) {
    await fb.restoreFromSettings();
    await fb.refresh();
  }
});
</script>

<template>
  <aside class="file-browser">
    <div class="fb-header">
      <span class="fb-title">Archivos</span>
      <div class="fb-actions">
        <button class="fb-btn" :disabled="fb.currentPath === '/'" @click="fb.goUp" title="Subir">↑</button>
        <button class="fb-btn" @click="fb.refresh()" title="Refrescar">↻</button>
      </div>
    </div>
    <div class="current-dir" :title="fb.currentPath">{{ shortPath(fb.currentPath) }}</div>
    <div class="file-list">
      <div
        v-for="entry in fb.entries"
        :key="entry.path"
        class="file-row"
        :class="{ dir: entry.is_dir, audio: entry.is_audio }"
        draggable="true"
        @dragstart="entry.is_audio && onDragStart($event, entry.path)"
        @click="onClickEntry(entry)"
      >
        <span class="file-icon">{{ entry.is_dir ? '▸' : '♪' }}</span>
        <span class="file-name" :title="entry.path">{{ entry.name }}</span>
      </div>
      <div v-if="!fb.loading && fb.entries.length === 0" class="empty-state">
        Directorio vacío
      </div>
      <div v-if="fb.loading" class="empty-state">Cargando...</div>
    </div>
  </aside>
</template>

<style scoped>
.file-browser {
  width: 240px;
  min-width: 240px;
  background: var(--bg-surface);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  padding: 0.5rem 0.5rem 0.5rem 0.6rem;
  gap: 0.4rem;
  overflow: hidden;
}

.fb-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.fb-title {
  font-size: 0.65rem;
  font-weight: 700;
  letter-spacing: 0.1em;
  color: var(--text-muted);
  text-transform: uppercase;
}

.fb-actions {
  display: flex;
  gap: 0.25rem;
}

.fb-btn {
  background: none;
  border: 1px solid var(--border);
  color: var(--text-muted);
  padding: 0.1rem 0.45rem;
  border-radius: 4px;
  cursor: pointer;
  font-size: 0.85rem;
  line-height: 1;
  transition: all 0.12s;
}
.fb-btn:hover:not(:disabled) {
  border-color: var(--amber);
  color: var(--amber);
}
.fb-btn:disabled {
  opacity: 0.3;
  cursor: default;
}

.current-dir {
  font-size: 0.7rem;
  color: var(--text-muted);
  font-family: var(--font-mono);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 0.1rem 0;
}

.file-list {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-height: 0;
}

.file-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.3rem 0.4rem;
  border-radius: 4px;
  cursor: pointer;
  font-size: 0.8rem;
  color: var(--text-muted);
  transition: background 0.1s;
  user-select: none;
}
.file-row:hover {
  background: var(--bg-hover);
}
.file-row.dir {
  color: var(--text-secondary);
  font-weight: 500;
}
.file-icon {
  width: 0.95rem;
  text-align: center;
  font-size: 0.7rem;
  color: var(--text-muted);
  flex-shrink: 0;
}
.file-row.audio .file-icon {
  color: var(--amber);
}
.file-name {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  flex: 1;
  min-width: 0;
}

.empty-state {
  color: var(--text-muted);
  text-align: center;
  padding: 0.8rem 0.5rem;
  font-size: 0.78rem;
}
</style>
