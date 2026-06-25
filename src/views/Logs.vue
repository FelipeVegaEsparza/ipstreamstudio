<script setup lang="ts">
import { onMounted, onUnmounted, ref, computed, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";

const lines = ref<string[]>([]);
const filter = ref("");
const autoScroll = ref(true);
const container = ref<HTMLElement | null>(null);
let intervalId: ReturnType<typeof setInterval> | null = null;

// Interceptar console nativo para mandarlo al buffer de Rust
const origLog = console.log;
const origWarn = console.warn;
const origError = console.error;

function hookConsole() {
  console.log = (...args: unknown[]) => {
    origLog(...args);
    const msg = args.map(a => (typeof a === "object" ? JSON.stringify(a) : String(a))).join(" ");
    invoke("push_frontend_log", { level: "LOG", message: msg }).catch(() => {});
  };
  console.warn = (...args: unknown[]) => {
    origWarn(...args);
    const msg = args.map(a => (typeof a === "object" ? JSON.stringify(a) : String(a))).join(" ");
    invoke("push_frontend_log", { level: "WARN", message: msg }).catch(() => {});
  };
  console.error = (...args: unknown[]) => {
    origError(...args);
    const msg = args.map(a => (typeof a === "object" ? JSON.stringify(a) : String(a))).join(" ");
    invoke("push_frontend_log", { level: "ERROR", message: msg }).catch(() => {});
  };
}

function unhookConsole() {
  console.log = origLog;
  console.warn = origWarn;
  console.error = origError;
}

const filteredLines = computed(() => {
  if (!filter.value) return lines.value;
  const lower = filter.value.toLowerCase();
  return lines.value.filter(l => l.toLowerCase().includes(lower));
});

async function fetchLogs() {
  try {
    lines.value = await invoke<string[]>("get_logs");
  } catch {
    // ignore
  }
}

async function clearLogs() {
  try {
    await invoke("clear_logs");
    lines.value = [];
  } catch {
    // ignore
  }
}

function copyLogs() {
  const text = filteredLines.value.join("\n");
  navigator.clipboard.writeText(text).catch(() => {});
}

function formatLine(line: string): string {
  return line;
}

function lineClass(line: string): string {
  if (line.includes("ERROR") || line.includes("panic")) return "log-error";
  if (line.includes("WARN")) return "log-warn";
  if (line.includes("DEBUG")) return "log-debug";
  return "";
}

function onScroll() {
  if (!container.value) return;
  const el = container.value;
  autoScroll.value = el.scrollHeight - el.scrollTop - el.clientHeight < 50;
}

onMounted(async () => {
  hookConsole();
  await fetchLogs();
  intervalId = setInterval(fetchLogs, 1500);
});

onUnmounted(() => {
  unhookConsole();
  if (intervalId) clearInterval(intervalId);
});
</script>

<template>
  <div class="logs-page">
    <header class="logs-header">
      <h1>Registro de eventos</h1>
      <div class="logs-toolbar">
        <input
          v-model="filter"
          class="logs-filter"
          placeholder="Filtrar…"
        />
        <label class="logs-autoscroll">
          <input type="checkbox" v-model="autoScroll" />
          Auto-scroll
        </label>
        <button class="btn-uniform compact" @click="copyLogs" title="Copiar todo al portapapeles">📋 Copiar</button>
        <button class="btn-uniform compact danger" @click="clearLogs" title="Limpiar registro">🗑 Limpiar</button>
      </div>
    </header>
    <div
      ref="container"
      class="logs-container"
      @scroll="onScroll"
    >
      <div
        v-for="(line, i) in filteredLines"
        :key="i"
        class="log-line"
        :class="lineClass(line)"
      >{{ formatLine(line) }}</div>
      <div v-if="filteredLines.length === 0" class="log-empty">
        {{ lines.length === 0 ? 'Esperando eventos…' : 'Sin resultados para el filtro' }}
      </div>
    </div>
    <div class="logs-footer">
      <span class="logs-count">{{ filteredLines.length }} / {{ lines.length }} líneas</span>
    </div>
  </div>
</template>

<style scoped>
.logs-page {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 1rem;
  gap: 0.5rem;
}

.logs-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  flex-shrink: 0;
}
.logs-header h1 {
  font-size: 0.95rem;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
  white-space: nowrap;
}

.logs-toolbar {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  flex-wrap: wrap;
}

.logs-filter {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: 4px;
  padding: 0.3rem 0.5rem;
  color: var(--text-primary);
  font-size: 0.8rem;
  font-family: inherit;
  width: 180px;
  outline: none;
}
.logs-filter:focus {
  border-color: var(--amber);
}

.logs-autoscroll {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  font-size: 0.7rem;
  color: var(--text-muted);
  cursor: pointer;
  white-space: nowrap;
}
.logs-autoscroll input {
  accent-color: var(--amber);
}

.logs-container {
  flex: 1;
  overflow-y: auto;
  background: var(--bg-deep);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0.4rem;
  font-family: var(--font-mono);
  font-size: 0.7rem;
  line-height: 1.5;
  min-height: 0;
}

.log-line {
  padding: 0.05rem 0.3rem;
  border-radius: 2px;
  white-space: pre-wrap;
  word-break: break-all;
  color: var(--text-secondary);
}
.log-line.log-error {
  color: var(--red);
  background: rgba(239, 68, 68, 0.06);
}
.log-line.log-warn {
  color: #d97706;
  background: rgba(217, 119, 6, 0.06);
}
.log-line.log-debug {
  color: var(--text-muted);
}

.log-empty {
  padding: 1rem;
  text-align: center;
  color: var(--text-muted);
  font-family: var(--font);
  font-size: 0.8rem;
}

.logs-footer {
  flex-shrink: 0;
  display: flex;
  justify-content: flex-end;
}
.logs-count {
  font-size: 0.65rem;
  font-family: var(--font-mono);
  color: var(--text-muted);
}
</style>
