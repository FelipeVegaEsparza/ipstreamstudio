import { onMounted, onUnmounted, ref } from "vue";

/**
 * Reloj en vivo que actualiza una vez por segundo.
 * Devuelve un ref<string> con formato HH:MM:SS en hora local.
 * El interval se limpia automáticamente al desmontar el componente.
 */
export function useClock() {
  const time = ref(formatNow());

  let intervalId: ReturnType<typeof setInterval> | null = null;

  function formatNow(): string {
    const d = new Date();
    const h = String(d.getHours()).padStart(2, "0");
    const m = String(d.getMinutes()).padStart(2, "0");
    const s = String(d.getSeconds()).padStart(2, "0");
    return `${h}:${m}:${s}`;
  }

  onMounted(() => {
    intervalId = setInterval(() => {
      time.value = formatNow();
    }, 1000);
  });

  onUnmounted(() => {
    if (intervalId !== null) {
      clearInterval(intervalId);
      intervalId = null;
    }
  });

  return { time };
}
