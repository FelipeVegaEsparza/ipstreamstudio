<script setup lang="ts">
import { ref, onMounted, onUnmounted, computed } from "vue";
import { useRouter } from "vue-router";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import PlayerBar from "@/components/PlayerBar.vue";
import FileBrowser from "@/components/FileBrowser.vue";
import LoaderScreen from "@/components/LoaderScreen.vue";
import VUMeter from "@/components/VUMeter.vue";
import { usePlayerStore } from "@/stores/player";
import { useStreamStore } from "@/stores/stream";
import { useFileBrowserStore } from "@/stores/fileBrowser";
import { useRadioStore } from "@/stores/radio";
import { useThemeStore } from "@/stores/theme";
import type { EngineSnapshot, StreamStatus } from "@/types/api";
import { notifyError } from "@/composables/useNotify";

const router = useRouter();
const player = usePlayerStore();
const stream = useStreamStore();
const fb = useFileBrowserStore();
const radio = useRadioStore();
const theme = useThemeStore();
const displayLevel = computed(() => player.micLevel > 0.01 ? player.micLevel : player.vuLevel);
let unlistenSnapshot: (() => void) | null = null;
let unlistenStream: (() => void) | null = null;

const isErrorStatus = (s: unknown): boolean =>
  typeof s === 'object' && s !== null && 'Error' in s;

const streamBusy = ref(false);
const streamBtnLabel = computed(() => {
  const s = stream.status;
  if (s === 'Connected') return 'Desconectar';
  if (s === 'Connecting') return 'Conectando…';
  if (isErrorStatus(s)) return 'Reconectar';
  return 'Conectar transmisión';
});
const streamBtnClass = computed(() => {
  const s = stream.status;
  if (s === 'Connected') return 'is-on';
  if (s === 'Connecting') return 'is-pending';
  if (isErrorStatus(s)) return 'is-error';
  return 'is-off';
});
const streamBtnTitle = computed(() => {
  const s = stream.status;
  if (s === 'Connected') return 'Desconectar del servidor de streaming';
  if (s === 'Connecting') return 'Conectando al servidor de streaming…';
  if (isErrorStatus(s)) {
    const err = (s as { Error: string }).Error;
    return `Error: ${err}. Click para reintentar.`;
  }
  return 'Conectar al servidor de streaming configurado';
});
async function toggleStream() {
  if (streamBusy.value) return;
  if (stream.status === 'Connected' || stream.status === 'Connecting') {
    streamBusy.value = true;
    try {
      await stream.disconnect();
    } finally {
      streamBusy.value = false;
    }
    return;
  }
  streamBusy.value = true;
  try {
    await stream.connect();
  } catch (e) {
    await notifyError('No se pudo conectar al streaming', String(e));
  } finally {
    streamBusy.value = false;
  }
}

const navItems = [
  { to: "/", label: "Operador", icon: "◆" },
  { to: "/playlists", label: "Listas", icon: "≡" },
  { to: "/schedule", label: "Programación", icon: "◷" },
  { to: "/logs", label: "Registro", icon: "☰" },
  { to: "/settings", label: "Config", icon: "⚙" },
];

function navigate(event: MouseEvent, path: string) {
  event.preventDefault();
  if (router.currentRoute.value.path !== path) {
    router.push(path);
  }
}

function isActive(path: string): boolean {
  if (path === "/") return router.currentRoute.value.path === "/";
  return router.currentRoute.value.path.startsWith(path);
}

let lastQueueIndex = -1;

onMounted(async () => {
  await stream.init();
  await radio.init();
  await theme.init();
  unlistenSnapshot = await listen<EngineSnapshot>("engine-snapshot", (e) => {
    player.applySnapshot(e.payload);
    // Persistir el índice de la cola AL AIRE para restaurarlo en el próximo
    // inicio. Solo cuando cambia (evita golpear SQLite en cada snapshot).
    const idx = e.payload.queue_index;
    if (idx !== lastQueueIndex) {
      lastQueueIndex = idx;
      invoke("set_setting", { key: "on_air_current_index", value: String(idx) })
        .catch(() => { /* noop */ });
    }
  });
  unlistenStream = await listen<StreamStatus>("stream-status", (e) => {
    stream.setStatus(e.payload);
  });
});

onUnmounted(() => {
  unlistenSnapshot?.();
  unlistenStream?.();
});

</script>

<template>
  <div class="app-layout">
    <LoaderScreen />
    <header class="topbar">
      <a href="#/" class="brand" :class="{ active: isActive('/') }" @click="navigate($event, '/')">
        <img src="/logo.png" alt="Ipstream Estudio" class="brand-logo" />
      </a>
      <nav class="topbar-nav">
        <a
          v-for="item in navItems"
          :key="item.to"
          :href="`#${item.to}`"
          class="nav-item"
          :class="{ active: isActive(item.to) }"
          :title="item.label"
          @click="navigate($event, item.to)"
        >
          <span class="nav-icon">{{ item.icon }}</span>
          <span class="nav-label">{{ item.label }}</span>
        </a>
      </nav>
      <div v-if="radio.name" class="topbar-center" :title="radio.name">
        <span class="topbar-radio-name" :class="{ 'is-on': stream.status === 'Connected' }">{{ radio.name }}</span>
      </div>
      <div v-else class="topbar-center"></div>
      <button
        class="btn-uniform sidebar-toggle"
        :class="{ active: !fb.sidebarCollapsed }"
        @click="fb.toggleSidebar()"
        :title="fb.sidebarCollapsed ? 'Mostrar navegador de archivos' : 'Ocultar navegador de archivos'"
      >
        <svg v-if="fb.sidebarCollapsed" width="14" height="14" viewBox="0 0 16 16" fill="none">
          <path d="M5 3L11 8L5 13" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
        <svg v-else width="14" height="14" viewBox="0 0 16 16" fill="none">
          <path d="M11 3L5 8L11 13" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
        <span>ARCHIVOS</span>
      </button>
      <div class="topbar-right">
        <button
          class="btn-uniform stream-btn"
          :class="streamBtnClass"
          :disabled="streamBusy"
          @click="toggleStream"
          :title="streamBtnTitle"
        >
          <svg class="stream-btn-icon" width="16" height="16" viewBox="0 0 16 16" fill="none">
            <circle cx="8" cy="8" r="2" fill="currentColor"/>
            <path d="M8 1.5 A6.5 6.5 0 0 1 14.5 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>
            <path d="M8 4 A4 4 0 0 1 12 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>
          </svg>
          <span class="stream-btn-label">{{ streamBtnLabel }}</span>
        </button>
      </div>
    </header>

    <div class="app-body">
      <FileBrowser v-if="!fb.sidebarCollapsed" class="global-fb" />
      <VUMeter :level="displayLevel" :vertical="true" class="app-vu" />
      <main class="main-content">
        <RouterView />
      </main>
    </div>
    <PlayerBar />
  </div>
</template>

<style>
:root {
  --bg-deep: #08080e;
  --bg-surface: #0d0d1a;
  --bg-elevated: #14142b;
  --bg-hover: #1e1e3a;
  --border-subtle: rgba(255, 255, 255, 0.06);
  --border: rgba(255, 255, 255, 0.08);
  --text-primary: #f3f4f6;
  --text-secondary: #9ca3af;
  --text-muted: #6b7280;
  --amber: #43B0E3;
  --amber-deep: #1C53B2;
  --amber-glow: rgba(67, 176, 227, 0.12);
  --amber-dim: rgba(67, 176, 227, 0.06);
  --green: #10b981;
  --red: #ef4444;
  --radius: 10px;
  --radius-sm: 6px;
  --font: -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Helvetica Neue', Arial, sans-serif;
  --font-mono: 'SF Mono', 'Fira Code', 'Cascadia Code', monospace;
  --text-gradient-start: var(--amber-deep);
  --text-gradient-mid: var(--amber);
  --text-gradient-highlight: #93d5f1;
  --text-gradient-end: var(--amber);
  --text-gradient-last: var(--amber-deep);
  --logo-glow: rgba(67, 176, 227, 0.35);
  --logo-glow-strong: rgba(67, 176, 227, 0.55);
}

:root.light {
  --bg-deep: #f8f9fa;
  --bg-surface: #ffffff;
  --bg-elevated: #ffffff;
  --bg-hover: #e9ecef;
  --border-subtle: rgba(0, 0, 0, 0.06);
  --border: rgba(0, 0, 0, 0.1);
  --text-primary: #1f2937;
  --text-secondary: #4b5563;
  --text-muted: #6b7280;
  --amber: #43B0E3;
  --amber-deep: #1C53B2;
  --amber-glow: rgba(67, 176, 227, 0.12);
  --amber-dim: rgba(67, 176, 227, 0.06);
  --green: #059669;
  --red: #dc2626;
  --logo-glow: rgba(67, 176, 227, 0.2);
  --logo-glow-strong: rgba(67, 176, 227, 0.35);
}

* { margin: 0; padding: 0; box-sizing: border-box; }

body {
  font-family: var(--font);
  background: var(--bg-deep);
  color: var(--text-primary);
  overflow: hidden;
  font-size: 14px;
  line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}

::selection { background: var(--amber-glow); color: var(--amber); }

.app-layout {
  display: grid;
  grid-template-rows: 100px 1fr 100px;
  height: 100vh;
  overflow: hidden;
}

/* TOPBAR */
.topbar {
  display: flex;
  align-items: center;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border);
  padding: 0 0.5rem;
  gap: 0.5rem;
  min-height: 100px;
  height: 100px;
}

.brand {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  padding: 0.4rem 0.85rem;
  text-decoration: none;
  color: var(--text-primary);
  border-right: 1px solid var(--border-subtle);
  height: 100%;
  min-width: 200px;
}
.brand-logo {
  height: 56px;
  width: auto;
  display: block;
}

.topbar-nav {
  display: flex;
  align-items: center;
  gap: 1px;
  height: 100%;
  flex: 0 1 auto;
}

.topbar-center {
  flex: 1 1 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  padding: 0 1rem;
}
.topbar-radio-name {
  font-size: 1.55rem;
  font-weight: 700;
  letter-spacing: 0.015em;
  background: linear-gradient(
    100deg,
    var(--text-gradient-start) 0%,
    var(--text-gradient-mid) 35%,
    var(--text-gradient-highlight) 50%,
    var(--text-gradient-end) 65%,
    var(--text-gradient-last) 100%
  );
  background-size: 250% 100%;
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
  -webkit-text-fill-color: transparent;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 100%;
  text-align: center;
  animation: radio-shimmer 5.5s ease-in-out infinite;
  filter: drop-shadow(0 1px 0 rgba(0, 0, 0, 0.25));
  transition: animation-duration 0.3s, filter 0.25s;
  cursor: default;
  user-select: none;
}
.topbar-radio-name:hover {
  animation-duration: 2.5s;
  filter: drop-shadow(0 0 10px var(--logo-glow-strong));
}
.topbar-radio-name.is-on {
  background-image: linear-gradient(
    100deg,
    #047857 0%,
    var(--green) 35%,
    #6ee7b7 50%,
    var(--green) 65%,
    #047857 100%
  );
  animation-duration: 3.5s;
}
.topbar-radio-name.is-on:hover {
  filter: drop-shadow(0 0 10px var(--green));
}
@keyframes radio-shimmer {
  0% { background-position: 100% 50%; }
  100% { background-position: -100% 50%; }
}

.sidebar-toggle {
  margin-left: 0.5rem;
}
.sidebar-toggle.active {
  border-color: var(--text-secondary);
  color: var(--text-primary);
  background: var(--bg-elevated);
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  padding: 0.4rem 0.85rem;
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  text-decoration: none;
  font-size: 0.8rem;
  font-weight: 500;
  transition: all 0.12s;
  position: relative;
  height: 70%;
}
.nav-icon {
  font-size: 0.85rem;
  width: 1rem;
  text-align: center;
  transition: color 0.12s;
}
.nav-item:hover {
  background: var(--bg-hover);
  color: var(--text-secondary);
}
.nav-item:hover .nav-icon { color: var(--amber); }
.nav-item.active {
  background: var(--amber-dim);
  color: var(--amber);
}
.nav-item.active .nav-icon { color: var(--amber); }
.nav-item.active::after {
  content: '';
  position: absolute;
  left: 50%;
  bottom: -10px;
  transform: translateX(-50%);
  width: 24px;
  height: 2px;
  background: var(--amber);
  border-radius: 2px;
  box-shadow: 0 0 8px rgba(245, 158, 11, 0.5);
}

.topbar-right {
  display: flex;
  align-items: center;
  gap: 0.6rem;
  padding-right: 0.75rem;
  height: 100%;
}

.app-vu {
  height: 100%;
  width: 30px;
  flex-shrink: 0;
  border-right: 1px solid var(--border-subtle);
}

.stream-btn {
  gap: 0.6rem;
  padding: 0 1.2rem;
  font-size: 0.82rem;
}
.stream-btn-icon { flex-shrink: 0; }
.stream-btn-label { white-space: nowrap; }
.stream-btn.is-off {
  background: var(--bg-elevated);
  border-color: var(--text-muted);
  color: var(--text-primary);
}
.stream-btn.is-off:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--text-secondary);
}
.stream-btn.is-on {
  background: var(--green);
  border-color: var(--green);
  color: #000;
  box-shadow: 0 0 0 4px rgba(16, 185, 129, 0.18);
}
.stream-btn.is-on:hover:not(:disabled) {
  background: #0ea372;
  border-color: #0ea372;
  color: #000;
  box-shadow: 0 0 0 6px rgba(16, 185, 129, 0.24);
}
.stream-btn.is-on .stream-btn-icon { animation: pulse 1.5s ease-in-out infinite; }
.stream-btn.is-pending {
  background: var(--bg-elevated);
  border-color: var(--text-secondary);
  color: var(--text-primary);
  box-shadow: 0 0 0 2px rgba(255, 255, 255, 0.06);
}
.stream-btn.is-pending .stream-btn-icon { animation: pulse 0.7s ease-in-out infinite; }
.stream-btn.is-error {
  background: rgba(239, 68, 68, 0.18);
  border-color: var(--red);
  color: var(--red);
  box-shadow: 0 0 0 4px rgba(239, 68, 68, 0.14);
}
.stream-btn.is-error:hover:not(:disabled) {
  background: rgba(239, 68, 68, 0.28);
  box-shadow: 0 0 0 6px rgba(239, 68, 68, 0.2);
}

/* APP BODY */
.app-body {
  display: flex;
  overflow: hidden;
  min-height: 0;
}

.main-content {
  flex: 1;
  overflow-y: auto;
  padding: 1.5rem 2rem;
  background:
    radial-gradient(ellipse 80% 60% at 50% -20%, rgba(245, 158, 11, 0.03) 0%, transparent 70%),
    var(--bg-deep);
  min-width: 0;
}

::-webkit-scrollbar { width: 4px; height: 4px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: var(--border); border-radius: 2px; }
::-webkit-scrollbar-thumb:hover { background: var(--text-muted); }

h1 { font-size: 1.6rem; font-weight: 600; margin-bottom: 1rem; color: var(--text-primary); letter-spacing: -0.01em; }
h2 { font-size: 0.9rem; font-weight: 600; margin-bottom: 0.65rem; color: var(--text-primary); }
h3 { font-size: 0.65rem; font-weight: 600; text-transform: uppercase; letter-spacing: 0.08em; color: var(--text-muted); margin-bottom: 0.3rem; }

input, select, textarea {
  font-family: var(--font);
  font-size: 0.85rem;
  padding: 0.4rem 0.55rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  color: var(--text-primary);
  outline: none;
  transition: border-color 0.2s, box-shadow 0.2s;
}
input:focus, select:focus {
  border-color: var(--amber);
  box-shadow: 0 0 0 3px var(--amber-glow);
}
input[type="range"] { border: none; background: none; padding: 0; box-shadow: none; accent-color: var(--amber); }
label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.75rem; color: var(--text-muted); font-weight: 500; }
button { font-family: var(--font); font-size: 0.85rem; cursor: pointer; transition: all 0.15s; }

.btn-primary,
.btn-danger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  height: 56px;
  padding: 0 1.1rem;
  border: 2px solid var(--border);
  border-radius: 8px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font-family: var(--font);
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  cursor: pointer;
  transition: all 0.15s;
  user-select: none;
}
.btn-primary:hover,
.btn-danger:hover {
  border-color: var(--amber);
  color: var(--amber);
  background: var(--bg-surface);
}
.btn-primary:disabled,
.btn-danger:disabled { opacity: 0.4; cursor: not-allowed; }
.btn-danger:hover {
  border-color: var(--red);
  color: var(--red);
  background: rgba(239, 68, 68, 0.08);
}

.card { background: var(--bg-elevated); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.9rem 1rem; }
.card + .card { margin-top: 0.6rem; }
.empty-state { color: var(--text-muted); text-align: center; padding: 1.5rem 1rem; font-size: 0.85rem; }

.badge { display: inline-block; font-size: 0.62rem; padding: 0.1rem 0.4rem; border-radius: 3px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.05em; }
.badge-on { background: rgba(16, 185, 129, 0.12); color: var(--green); }
.badge-off { background: rgba(107, 114, 128, 0.15); color: var(--text-muted); }

.table-wrap { border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; background: var(--bg-elevated); }
table { width: 100%; border-collapse: collapse; }
th {
  text-align: left;
  padding: 0.45rem 0.65rem;
  font-size: 0.68rem;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-muted);
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border);
}
td {
  padding: 0.4rem 0.65rem;
  font-size: 0.82rem;
  border-bottom: 1px solid var(--border);
  color: var(--text-secondary);
}
tbody tr:hover td { background: var(--bg-hover); }
tbody tr:last-child td { border-bottom: none; }

@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.3; } }
.app-layout { animation: fadeUp 0.3s ease-out; }
@keyframes fadeUp { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: translateY(0); } }

/* ==== Botón unificado (estilo micrófono) ====
   Altura, borde, fondo y tipografía consistentes en toda la app.
   Modificadores:
     .btn-uniform         → tamaño estándar (height 56px, padding horizontal generoso)
     .btn-uniform.compact → más bajo y chico para tablas / filas
     .btn-uniform.danger  → color rojo en hover (en lugar de ámbar)
*/
.btn-uniform {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  height: 56px;
  padding: 0 1.1rem;
  border: 2px solid var(--border);
  border-radius: 8px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font-family: var(--font);
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  cursor: pointer;
  transition: all 0.15s;
  user-select: none;
}
.btn-uniform:hover:not(:disabled):not(.is-on) {
  border-color: var(--amber);
  color: var(--amber);
  background: var(--bg-surface);
}
.btn-uniform:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}
.btn-uniform.is-on {
  background: var(--red);
  color: #fff;
  border-color: var(--red);
  box-shadow: 0 0 0 4px rgba(239, 68, 68, 0.18);
}
.btn-uniform.is-on:hover { background: #dc2626; border-color: #dc2626; }
.btn-uniform.danger:hover:not(:disabled) {
  border-color: var(--red);
  color: var(--red);
  background: rgba(239, 68, 68, 0.08);
}
.btn-uniform.compact {
  height: auto;
  min-height: 32px;
  padding: 0.35rem 0.7rem;
  font-size: 0.72rem;
}
</style>
