<template>
  <Transition name="loader-fade">
    <div v-if="visible" class="loader-screen">
      <div class="loader-bg-glow"></div>
      <div class="loader-content">
        <img src="/logo.png" alt="Ipstream Estudio" class="loader-logo" />
        <div class="loader-url">www.ipstream.cl</div>
        <div class="loader-pulse">
          <span></span>
          <span></span>
          <span></span>
        </div>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { EngineSnapshot } from "@/types/api";

const visible = ref(true);
let unlisten: UnlistenFn | null = null;
let safetyTimer: ReturnType<typeof setTimeout> | null = null;
let hideTimer: ReturnType<typeof setTimeout> | null = null;
let readyAt: number | null = null;

const MIN_DISPLAY_MS = 2500;
const SAFETY_TIMEOUT_MS = 10000;

function maybeHide() {
  if (!readyAt) return;
  const elapsed = Date.now() - readyAt;
  if (elapsed >= MIN_DISPLAY_MS) {
    visible.value = false;
  } else {
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      visible.value = false;
    }, MIN_DISPLAY_MS - elapsed);
  }
}

function markReady() {
  if (readyAt !== null) return;
  readyAt = Date.now();
  maybeHide();
}

onMounted(async () => {
  readyAt = Date.now();
  safetyTimer = setTimeout(() => {
    visible.value = false;
  }, SAFETY_TIMEOUT_MS);
  try {
    unlisten = await listen<EngineSnapshot>("engine-snapshot", () => {
      markReady();
      unlisten?.();
    });
  } catch {
    // si falla el listener, el safetyTimer ya cubre la salida
  }
  setTimeout(markReady, 800);
});

onUnmounted(() => {
  if (unlisten) unlisten();
  if (safetyTimer) clearTimeout(safetyTimer);
  if (hideTimer) clearTimeout(hideTimer);
});
</script>

<style scoped>
.loader-screen {
  position: fixed;
  inset: 0;
  z-index: 9999;
  background: var(--bg-deep);
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: all;
  overflow: hidden;
}

.loader-bg-glow {
  position: absolute;
  inset: 0;
  background:
    radial-gradient(ellipse 600px 300px at 50% 50%, var(--amber-glow) 0%, transparent 70%),
    radial-gradient(ellipse 400px 200px at 50% 60%, var(--amber-dim) 0%, transparent 70%);
  pointer-events: none;
}

.loader-content {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 1.6rem;
  animation: loader-enter 0.5s ease-out;
  position: relative;
}

.loader-logo {
  width: 320px;
  height: auto;
  filter: drop-shadow(0 0 32px var(--logo-glow));
  animation: logo-pulse 3s ease-in-out infinite;
}

.loader-url {
  font-size: 0.95rem;
  font-weight: 500;
  letter-spacing: 0.18em;
  text-transform: lowercase;
  color: var(--amber);
  opacity: 0.85;
  font-family: var(--font-mono);
  margin-top: 0.25rem;
}

.loader-pulse {
  display: flex;
  gap: 0.5rem;
  margin-top: 1rem;
}
.loader-pulse span {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--amber);
  opacity: 0.5;
  animation: loader-bounce 1.4s ease-in-out infinite;
}
.loader-pulse span:nth-child(2) { animation-delay: 0.18s; }
.loader-pulse span:nth-child(3) { animation-delay: 0.36s; }

@keyframes loader-bounce {
  0%, 80%, 100% { transform: scale(0.5); opacity: 0.35; }
  40% { transform: scale(1); opacity: 1; }
}

@keyframes logo-pulse {
  0%, 100% { filter: drop-shadow(0 0 32px var(--logo-glow)); }
  50% { filter: drop-shadow(0 0 48px var(--logo-glow-strong)); }
}

@keyframes loader-enter {
  from { opacity: 0; transform: translateY(10px); }
  to { opacity: 1; transform: translateY(0); }
}

.loader-fade-leave-active {
  transition: opacity 0.5s ease-out;
}
.loader-fade-leave-to {
  opacity: 0;
}
</style>
