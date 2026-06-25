<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useWeatherStore } from "@/stores/weather";
import { useClock } from "@/composables/useClock";

const weather = useWeatherStore();
const { time: clock } = useClock();

const announcing = ref(false);
const lastError = ref<string | null>(null);

async function announceNow() {
  if (announcing.value) return;
  announcing.value = true;
  lastError.value = null;
  try {
    await invoke("play_time_announcement");
  } catch (e) {
    lastError.value = String(e);
    console.error("announceNow:", e);
  } finally {
    announcing.value = false;
  }
}

async function announceWeather() {
  if (weather.busy) return;
  lastError.value = null;
  modalOpen.value = false;
  try {
    await weather.playNow();
  } catch {
    // El error ya quedó en weather.lastError. Mostramos el modal.
    modalError.value = weather.lastError ?? "Error desconocido";
    modalOpen.value = true;
  }
}

const modalOpen = ref(false);
const modalError = ref<string | null>(null);
function closeModal() {
  modalOpen.value = false;
  modalError.value = null;
}

function onTimeDragStart(e: DragEvent) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData("application/x-time-announcement", "1");
  e.dataTransfer.setData("text/plain", "__time_announcement__");
  e.dataTransfer.effectAllowed = "copy";
}

function formatTemp(t: number): string {
  const rounded = Math.round(t);
  return `${rounded}°C`;
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'h' || e.key === 'H') {
    announceNow();
    e.preventDefault();
  } else if (e.key === 't' || e.key === 'T') {
    announceWeather();
    e.preventDefault();
  }
}

onMounted(async () => {
  if (!weather.initialized) await weather.init();
  window.addEventListener("keydown", onKeyDown);
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeyDown);
});
</script>

<template>
  <aside class="right-panel">
    <!-- Header estilizado -->
    <header class="rp-header-block">
      <div class="rp-brand">OPERADOR</div>
      <div class="rp-clock">{{ clock }}</div>
    </header>

    <!-- Botones grandes: Anunciar hora + Anunciar temperatura (misma estética) -->
    <section class="rp-section rp-clock-action">
      <button
        type="button"
        class="big-action-btn"
        :class="{ busy: announcing }"
        :draggable="!announcing"
        @click="announceNow"
        @dragstart="onTimeDragStart"
        :title="announcing ? 'Reproduciendo…' : 'Click: anuncia la hora ahora. Arrastrá a la cola: la locución suena en esa posición.'"
      >
        <span class="big-action-handle" title="Arrastrable a la cola">⋮</span>
        <span class="big-action-icon">⏱</span>
        <span class="big-action-label">
          {{ announcing ? "Reproduciendo…" : "Anunciar hora" }}
        </span>
        <span class="big-action-hint">"Son las {{ clock.slice(0, 5) }}"</span>
        <span class="big-action-drag-hint">click o arrastrá a la cola</span>
        <span class="big-action-shortcut">H</span>
      </button>

      <button
        type="button"
        class="big-action-btn weather"
        :class="{ busy: weather.busy, disabled: !weather.config.enabled }"
        :disabled="weather.busy"
        @click="announceWeather"
        :title="weather.config.enabled
          ? 'Click: anuncia la temperatura actual de ' + weather.config.city
          : 'Click: abrir Configuración → Clima para configurar'"
      >
        <span class="big-action-icon">🌡️</span>
        <span class="big-action-label">
          {{ weather.busy ? 'Reproduciendo…' : 'Anunciar temperatura' }}
        </span>
        <span class="big-action-hint" v-if="weather.config.enabled">
          <template v-if="weather.currentTemp !== null">
            "{{ formatTemp(weather.currentTemp) }} en {{ weather.config.city || '—' }}"
          </template>
          <template v-else-if="weather.tempError">
            ⚠ {{ weather.tempError }}
          </template>
          <template v-else>obteniendo…</template>
        </span>
        <span class="big-action-hint" v-else>
          ⚠ no configurado
        </span>
        <span class="big-action-shortcut">T</span>
      </button>

      <div v-if="lastError" class="rp-flash err">✕ {{ lastError }}</div>
    </section>

    <!-- Modal de error del clima -->
    <Teleport to="body">
      <div v-if="modalOpen" class="modal-backdrop" @click.self="closeModal">
        <div class="modal-card">
          <div class="modal-icon">❌</div>
          <h3 class="modal-title">No se pudo obtener el clima</h3>
          <p class="modal-body">{{ modalError }}</p>
          <div class="modal-actions">
            <button class="btn-uniform compact" @click="closeModal">Cerrar</button>
          </div>
        </div>
      </div>
    </Teleport>


  </aside>
</template>

<style scoped>
.right-panel {
  width: 280px;
  min-width: 280px;
  background: var(--bg-surface);
  border-left: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  padding: 0.6rem 0.6rem 0.5rem 0.5rem;
  gap: 0.6rem;
  overflow: hidden;
}

.rp-header-block {
  display: flex;
  flex-direction: column;
  gap: 0.1rem;
  padding: 0.2rem 0.4rem 0.4rem 0.4rem;
  border-bottom: 1px solid var(--border);
}

.rp-brand {
  font-family: var(--font-mono);
  font-weight: 700;
  font-size: 0.85rem;
  letter-spacing: 0.18em;
  color: var(--amber);
  text-transform: uppercase;
}

.rp-clock {
  font-family: var(--font-mono);
  font-size: 1.5rem;
  font-weight: 600;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.05em;
  line-height: 1.1;
}

.rp-section {
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  overflow: hidden;
  min-height: 0;
}

.rp-clock-action {
  flex: 0 0 auto;
  padding: 0.5rem;
}

.big-action-btn {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 0.25rem;
  width: 100%;
  padding: 0.85rem 0.6rem 0.7rem 0.6rem;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  color: var(--text-primary);
  cursor: grab;
  font-family: inherit;
  transition: all 0.15s;
  position: relative;
  overflow: hidden;
  user-select: none;
  text-align: center;
  font-size: 1rem;
  outline: none;
  -webkit-appearance: none;
  appearance: none;
}
.big-action-btn + .big-action-btn { margin-top: 0.4rem; }
.big-action-btn:focus { outline: none; }
.big-action-btn:focus-visible {
  outline: 2px solid var(--text-secondary);
  outline-offset: 2px;
}
.big-action-btn:active { cursor: grabbing; }
.big-action-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--text-muted);
  transform: translateY(-1px);
}
.big-action-btn:active:not(:disabled) { transform: translateY(0); }
.big-action-btn:disabled,
.big-action-btn.busy {
  cursor: not-allowed;
  opacity: 0.65;
}
.big-action-btn.weather {
  cursor: pointer;
}
.big-action-btn.weather:active { cursor: pointer; }

.big-action-handle {
  position: absolute;
  top: 0.2rem;
  left: 0.4rem;
  font-size: 0.9rem;
  opacity: 0.4;
  line-height: 1;
  transition: opacity 0.15s;
}
.big-action-btn:hover .big-action-handle { opacity: 0.7; }

.big-action-icon {
  font-size: 1.5rem;
  line-height: 1;
}
.big-action-label {
  font-size: 0.82rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.08em;
}
.big-action-hint {
  font-size: 0.7rem;
  color: var(--text-muted);
  font-style: italic;
  font-family: var(--font-mono);
}
.big-action-drag-hint {
  font-size: 0.6rem;
  color: var(--text-muted);
  font-family: var(--font-mono);
  letter-spacing: 0.05em;
  opacity: 0.7;
  margin-top: 0.15rem;
}

.big-action-shortcut {
  position: absolute;
  top: 0.35rem;
  right: 0.35rem;
  width: 24px;
  height: 24px;
  border-radius: 5px;
  background: var(--amber);
  color: #000;
  font-size: 0.72rem;
  font-weight: 700;
  font-family: var(--font-mono);
  display: flex;
  align-items: center;
  justify-content: center;
  line-height: 1;
}

/* ==== Modal ==== */
.modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.55);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 9999;
  animation: fadeIn 0.15s ease-out;
}
.modal-card {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 1.4rem 1.5rem 1.2rem 1.5rem;
  max-width: 420px;
  width: 90%;
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
  animation: scaleIn 0.18s ease-out;
}
.modal-icon { font-size: 2.2rem; text-align: center; margin-bottom: 0.3rem; }
.modal-title {
  font-size: 1.05rem;
  font-weight: 600;
  color: var(--text-primary);
  text-align: center;
  margin: 0 0 0.6rem 0;
}
.modal-body {
  font-size: 0.85rem;
  color: var(--text-secondary);
  line-height: 1.5;
  margin: 0 0 1.1rem 0;
  text-align: center;
  word-break: break-word;
  white-space: pre-wrap;
}
.modal-actions {
  display: flex;
  justify-content: center;
  gap: 0.5rem;
}
@keyframes fadeIn { from { opacity: 0; } to { opacity: 1; } }
@keyframes scaleIn {
  from { transform: scale(0.92); opacity: 0; }
  to { transform: scale(1); opacity: 1; }
}

.rp-flash {
  font-size: 0.7rem;
  font-family: var(--font-mono);
  padding: 0.2rem 0.4rem;
  border-radius: 3px;
  text-align: center;
  margin-top: 0.3rem;
}
.rp-flash.ok { color: var(--green); background: rgba(16, 185, 129, 0.08); }
.rp-flash.err { color: var(--red); background: rgba(239, 68, 68, 0.08); }

</style>
