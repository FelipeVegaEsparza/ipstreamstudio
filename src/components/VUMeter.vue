<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from "vue";

const props = withDefaults(defineProps<{
  level: number;
  label?: string;
  vertical?: boolean;
}>(), {
  vertical: false,
});

const NUM_SEGMENTS = 32;

// Ballistic parameters (tiempos en ms)
const ATTACK_MS = 12;
const RELEASE_MS = 420;
const PEAK_HOLD_MS = 1800;
const DEAD_BAND = 0.008;

const smoothed = ref(0);
const peak = ref(0);
const peakTimer = ref<ReturnType<typeof setTimeout> | null>(null);
let raf: number | null = null;
let prevTarget = 0;

function tick() {
  const target = props.level;

  // Dead band: ignorar cambios minúsculos
  const diff = target - prevTarget;
  if (Math.abs(diff) <= DEAD_BAND && Math.abs(target - smoothed.value) <= DEAD_BAND) {
    raf = requestAnimationFrame(tick);
    prevTarget = target;
    return;
  }
  prevTarget = target;

  // dt ~16ms a 60fps
  const dt = 16;

  // Attack/release (filtro ballistic tipo envelope follower)
  let s = smoothed.value;
  if (target > s) {
    const coeff = 1 - Math.exp(-dt / ATTACK_MS);
    s += coeff * (target - s);
  } else {
    const coeff = 1 - Math.exp(-dt / RELEASE_MS);
    s += coeff * (target - s);
  }
  smoothed.value = s;

  // Peak hold: sube instantáneo al nivel actual
  if (s > peak.value) {
    peak.value = s;
    if (peakTimer.value) clearTimeout(peakTimer.value);
    peakTimer.value = setTimeout(() => {
      peakTimer.value = null;
    }, PEAK_HOLD_MS);
  }

  // Una vez vencido el hold, el peak decae lentamente hacia el nivel actual
  if (peak.value > s && peakTimer.value === null) {
    const peakRelease = 1 - Math.exp(-dt / 2000);
    peak.value += peakRelease * (s - peak.value);
  }

  raf = requestAnimationFrame(tick);
}

onMounted(() => {
  raf = requestAnimationFrame(tick);
});

onUnmounted(() => {
  if (raf) cancelAnimationFrame(raf);
  if (peakTimer.value) clearTimeout(peakTimer.value);
});

const segments = computed(() => {
  const active = Math.round(smoothed.value * NUM_SEGMENTS);
  return Array.from({ length: NUM_SEGMENTS }, (_, i) => i < active);
});

function segClass(index: number) {
  const ratio = index / NUM_SEGMENTS;
  if (ratio < 0.55) return "seg-green";
  if (ratio < 0.78) return "seg-amber";
  return "seg-red";
}
</script>

<template>
  <div
    class="vu-meter"
    :class="{ vertical }"
    :title="`${label || 'VU'}: ${Math.round(level * 100)}% (${Math.round(smoothed * 100)})`"
  >
    <div class="vu-bars" :class="{ vertical }">
      <div
        v-for="(on, i) in segments"
        :key="i"
        class="vu-seg"
        :class="[segClass(i), { active: on }]"
      />
    </div>
    <div
      class="vu-peak"
      :class="{ lit: peak > 0, vertical }"
      :style="{ opacity: peak > 0 ? (peak * 0.7 + 0.3) : 0 }"
    />
    <span v-if="label" class="vu-label">{{ label }}</span>
  </div>
</template>

<style scoped>
.vu-meter {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 42px;
  user-select: none;
}
.vu-meter.vertical {
  flex-direction: column-reverse;
  height: 100%;
  gap: 2px;
  padding: 6px 0;
}

.vu-label {
  font-size: 0.55rem;
  font-weight: 700;
  letter-spacing: 0.1em;
  color: var(--text-muted);
  writing-mode: vertical-lr;
  text-orientation: mixed;
}
.vu-meter:not(.vertical) .vu-label {
  writing-mode: initial;
  min-width: 1.8rem;
  text-align: right;
}

.vu-bars {
  display: flex;
  align-items: stretch;
  gap: 2px;
  height: 100%;
  padding: 4px 0;
}
.vu-bars.vertical {
  flex-direction: column-reverse;
  height: auto;
  width: 100%;
  flex: 1;
  padding: 0 4px;
  align-items: stretch;
  gap: 1px;
}

.vu-seg {
  width: 6px;
  border-radius: 1.5px;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid rgba(255, 255, 255, 0.04);
  transition: background 0.04s ease, border-color 0.04s ease, box-shadow 0.04s ease;
}
.vu-bars.vertical .vu-seg {
  width: auto;
  flex: 1;
  border-radius: 1.5px;
  min-height: 2px;
}

.vu-seg.seg-green.active {
  background: var(--green);
  border-color: var(--green);
  box-shadow: 0 0 5px rgba(16, 185, 129, 0.35);
}
.vu-seg.seg-amber.active {
  background: var(--amber);
  border-color: var(--amber);
  box-shadow: 0 0 6px rgba(245, 158, 11, 0.4);
}
.vu-seg.seg-red.active {
  background: var(--red);
  border-color: var(--red);
  box-shadow: 0 0 8px rgba(239, 68, 68, 0.5);
}

.vu-peak {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--amber);
  transition: opacity 0.04s ease;
  flex-shrink: 0;
}
.vu-peak.vertical {
  width: 6px;
  height: 4px;
  border-radius: 1.5px;
}
.vu-peak.lit {
  box-shadow: 0 0 6px rgba(245, 158, 11, 0.6);
}
</style>
