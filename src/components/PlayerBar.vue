<script setup lang="ts">
import { ref, onMounted, onUnmounted, computed, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { usePlayerStore } from "@/stores/player";
import { useQueueStore } from "@/stores/queue";
import { useStreamStore } from "@/stores/stream";
import type { EngineSnapshot } from "@/types/api";

const player = usePlayerStore();
const queue = useQueueStore();
const stream = useStreamStore();
const micActive = ref(false);
let unlisten: (() => void) | null = null;

const isErrorStatus = (s: unknown): boolean =>
  typeof s === "object" && s !== null && "Error" in s;

const airClass = computed(() => {
  if (stream.status === "Connected") return "on";
  if (stream.status === "Connecting") return "pending";
  return "off";
});
const airLabel = computed(() => {
  if (stream.status === "Connected") return "AL AIRE";
  if (stream.status === "Connecting") return "CONECTANDO";
  if (isErrorStatus(stream.status)) return "ERROR";
  return "FUERA DEL AIRE";
});
const airTitle = computed(() => `Stream: ${airLabel.value}`);

const onAirSince = ref<Date | null>(null);
const elapsed = ref("00:00:00");
let elapsedTimer: ReturnType<typeof setInterval> | null = null;

function formatElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function updateElapsed() {
  if (!onAirSince.value) {
    elapsed.value = "00:00:00";
    return;
  }
  elapsed.value = formatElapsed(Date.now() - onAirSince.value.getTime());
}

watch(() => stream.status, (s) => {
  if (s === "Connected") {
    onAirSince.value = new Date();
    updateElapsed();
    if (!elapsedTimer) {
      elapsedTimer = setInterval(updateElapsed, 1000);
    }
  } else {
    onAirSince.value = null;
    elapsed.value = "00:00:00";
    if (elapsedTimer) {
      clearInterval(elapsedTimer);
      elapsedTimer = null;
    }
  }
});

onMounted(async () => {
  unlisten = await listen<EngineSnapshot>("engine-snapshot", (e) => {
    player.applySnapshot(e.payload);
  });
});

onUnmounted(() => { unlisten?.(); });

async function toggleMic() {
  if (micActive.value) {
    await invoke("mic_stop");
    micActive.value = false;
  } else {
    try {
      await invoke("mic_start", { device: "" });
      micActive.value = true;
    } catch (e) {
      console.error("mic start failed:", e);
    }
  }
}

async function onMainClick() {
  if (player.isPlaying) {
    player.pause();
    return;
  }
  if (player.isPaused) {
    player.resume();
    return;
  }
  if (queue.tracks.length > 0) {
    const paths = queue.tracks.map(t => t.path);
    await player.setQueue(paths);
    player.playIndex(0);
  }
}

const mainDisabled = computed(() =>
  player.state === 'Stopped' && queue.tracks.length === 0
);
const transportDisabled = computed(() => player.state === 'Stopped');
</script>

<template>
  <div class="player-bar">
    <div class="pb-track">
      <div class="pb-title">{{ player.currentTrack?.title || 'Sin tema' }}</div>
      <div class="pb-state" :class="player.state.toLowerCase()">{{ player.state }}</div>
    </div>

    <div
      class="pb-air"
      :class="airClass"
      :title="airTitle"
    >
      <span class="pb-air-dot"></span>
      <span class="pb-air-label">{{ airLabel }}</span>
      <span class="pb-airtime" v-if="elapsed !== '00:00:00'">{{ elapsed }}</span>
    </div>

    <div class="pb-transport">
      <button
        class="tbtn tbtn-side"
        :disabled="transportDisabled"
        title="Anterior"
        @click="player.previous()"
      >
        <svg width="18" height="18" viewBox="0 0 18 18" fill="none">
          <path d="M13 3L6 9L13 15" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      </button>

      <button
        class="tbtn tbtn-main"
        :disabled="mainDisabled"
        :title="player.isPlaying ? 'Pausar' : 'Reproducir'"
        @click="onMainClick"
      >
        <svg v-if="player.isPlaying" width="22" height="22" viewBox="0 0 22 22" fill="none">
          <rect x="5" y="3" width="4" height="16" rx="1.5" fill="currentColor"/>
          <rect x="13" y="3" width="4" height="16" rx="1.5" fill="currentColor"/>
        </svg>
        <svg v-else width="22" height="22" viewBox="0 0 22 22" fill="none">
          <path d="M6 3L18 11L6 19V3Z" fill="currentColor"/>
        </svg>
      </button>

      <button
        class="tbtn tbtn-side"
        :disabled="transportDisabled"
        title="Siguiente"
        @click="player.next()"
      >
        <svg width="18" height="18" viewBox="0 0 18 18" fill="none">
          <path d="M5 3L12 9L5 15" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      </button>
    </div>

    <div class="pb-loop">
      <button
        class="loop-toggle"
        :class="{ on: player.loopQueue }"
        :title="player.loopQueue ? 'Repetición activa: al terminar vuelve al inicio' : 'Repetición desactivada: al terminar se detiene y desconecta'"
        @click="player.setLoopQueue(!player.loopQueue)"
      >
        <svg width="18" height="18" viewBox="0 0 20 20" fill="none">
          <path d="M2 10C2 6 5 3 10 3C13 3 15.5 4.5 17 6.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>
          <path d="M18 10C18 14 15 17 10 17C7 17 4.5 15.5 3 13.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>
          <path d="M13 6.5L17 6.5L17 2.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
          <path d="M7 13.5L3 13.5L3 17.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      </button>
    </div>

    <div class="pb-mic">
      <button
        class="mic-toggle"
        :class="{ on: micActive }"
        @click="toggleMic"
        :title="micActive ? 'Desactivar micrófono' : 'Activar micrófono'"
      >
        <svg width="16" height="16" viewBox="0 0 18 18" fill="none">
          <rect x="7" y="2" width="4" height="9" rx="2" stroke="currentColor" stroke-width="1.6"/>
          <path d="M4 9C4 12 6 14 9 14C12 14 14 12 14 9" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
          <path d="M9 14V16M6 16H12" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
        </svg>
        <span>MICRÓFONO</span>
      </button>
    </div>

    <div class="pb-volume">
      <span class="vol-label">VOL</span>
      <input
        type="range"
        min="0"
        max="1"
        step="0.05"
        :value="player.volume"
        @input="(e) => player.setVolume(parseFloat((e.target as HTMLInputElement).value))"
      />
      <span class="vol-text">{{ Math.round(player.volume * 100) }}%</span>
    </div>
  </div>
</template>

<style scoped>
.player-bar {
  height: 100px; min-height: 100px;
  background: var(--bg-surface);
  border-top: 1px solid var(--border);
  display: grid;
  grid-template-columns: 1fr auto auto auto auto 1fr;
  align-items: center;
  gap: 1rem;
  padding: 0 1.5rem;
}

.pb-track {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
}
.pb-title {
  font-weight: 500;
  font-size: 0.95rem;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text-primary);
}
.pb-state {
  font-size: 0.7rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.1em;
}
.pb-state.playing { color: var(--green); }
.pb-state.paused { color: var(--amber); }
.pb-state.stopped { color: var(--text-muted); }

.pb-air {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  height: 56px;
  padding: 0 1.1rem;
  border: 2px solid var(--border);
  border-radius: 8px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  cursor: default;
  user-select: none;
  transition: all 0.15s;
}
.pb-air.on {
  background: var(--green);
  color: #000;
  border-color: var(--green);
  box-shadow: 0 0 0 4px rgba(16, 185, 129, 0.18);
}
.pb-air.pending {
  background: var(--amber);
  color: #000;
  border-color: var(--amber);
  box-shadow: 0 0 0 4px rgba(245, 158, 11, 0.18);
}
.pb-air.off {
  opacity: 0.85;
}
.pb-air-dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--text-muted);
  flex-shrink: 0;
}
.pb-air.on .pb-air-dot {
  background: #000;
  animation: air-pulse 1.5s ease-in-out infinite;
}
.pb-air.pending .pb-air-dot {
  background: #000;
  animation: air-pulse 0.7s ease-in-out infinite;
}
@keyframes air-pulse {
  0%, 100% { opacity: 1; transform: scale(1); }
  50% { opacity: 0.55; transform: scale(0.85); }
}
.pb-airtime {
  font-family: var(--font-mono);
  font-size: 0.85rem;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.05em;
  margin-left: 0.1rem;
}
.pb-air.on .pb-airtime {
  color: #000;
}
.pb-air.pending .pb-airtime {
  color: #000;
}

.pb-transport {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.85rem;
}

.tbtn {
  display: flex;
  align-items: center;
  justify-content: center;
  background: none;
  border: 1px solid transparent;
  color: var(--text-secondary);
  border-radius: 50%;
  cursor: pointer;
  transition: all 0.15s;
  padding: 0;
}
.tbtn:hover:not(:disabled) {
  color: var(--amber);
  border-color: var(--border);
  background: var(--bg-hover);
}
.tbtn:disabled { opacity: 0.25; cursor: default; }

.tbtn-side {
  width: 48px; height: 48px;
}

.tbtn-main {
  width: 72px; height: 72px;
  color: var(--amber);
  background: var(--amber-dim);
  border-color: var(--amber);
  box-shadow: 0 0 0 4px rgba(245, 158, 11, 0.08);
}
.tbtn-main:hover:not(:disabled) {
  background: var(--amber);
  color: #000;
  box-shadow: 0 0 0 6px rgba(245, 158, 11, 0.18);
  transform: scale(1.05);
}

.pb-mic {
  display: flex;
  align-items: center;
  gap: 0.6rem;
  padding-left: 0.85rem;
  border-left: 1px solid var(--border-subtle);
}

.mic-toggle {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  height: 56px;
  padding: 0 1.1rem;
  border: 2px solid var(--border);
  border-radius: 8px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  cursor: pointer;
  transition: all 0.15s;
}
.mic-toggle:hover {
  border-color: var(--amber);
  color: var(--amber);
  background: var(--bg-surface);
}
.mic-toggle.on {
  background: var(--red);
  color: #fff;
  border-color: var(--red);
  box-shadow: 0 0 0 4px rgba(239, 68, 68, 0.18);
}
.mic-toggle.on:hover { background: #dc2626; border-color: #dc2626; }
.mic-toggle svg { flex-shrink: 0; }

.pb-volume {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
  justify-content: flex-end;
  padding-left: 0.85rem;
  border-left: 1px solid var(--border-subtle);
}
.vol-label {
  font-size: 0.65rem;
  font-weight: 700;
  letter-spacing: 0.1em;
  color: var(--text-muted);
}
.pb-volume input {
  flex: 1;
  max-width: 180px;
  accent-color: var(--amber);
}
.vol-text {
  font-size: 0.75rem;
  color: var(--text-muted);
  min-width: 2.6rem;
  text-align: right;
  font-family: var(--font-mono);
}

.pb-loop {
  display: flex;
  align-items: center;
}

.loop-toggle {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 44px;
  height: 44px;
  border-radius: 50%;
  background: none;
  border: 1px solid transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: all 0.15s;
}
.loop-toggle:hover {
  color: var(--amber);
  border-color: var(--border);
  background: var(--bg-hover);
}
.loop-toggle.on {
  color: var(--green);
  background: rgba(16, 185, 129, 0.08);
  border-color: var(--green);
}
.loop-toggle.on:hover {
  background: rgba(16, 185, 129, 0.15);
}
</style>
