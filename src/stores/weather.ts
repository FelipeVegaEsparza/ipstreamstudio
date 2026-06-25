import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { WeatherConfig } from "@/types/api";

const DEFAULTS: WeatherConfig = {
  enabled: false,
  city: "",
  cache_ttl_secs: 300,
  auto_interval: 0,
};

export const useWeatherStore = defineStore("weather", () => {
  const config = ref<WeatherConfig>({ ...DEFAULTS });
  const initialized = ref(false);
  const lastError = ref<string | null>(null);
  const lastAnnouncement = ref<string | null>(null);
  const busy = ref(false);
  const currentTemp = ref<number | null>(null);
  const tempError = ref<string | null>(null);
  let refreshHandle: ReturnType<typeof setInterval> | null = null;

  async function init() {
    if (initialized.value) return;
    initialized.value = true;
    try {
      const saved = await invoke<WeatherConfig | null>("get_weather_config");
      if (saved) {
        config.value = { ...DEFAULTS, ...saved };
      }
    } catch (e) {
      console.warn("weather init:", e);
    }
    if (config.value.enabled) {
      refreshTemp();
      startAutoRefresh();
    }
  }

  function startAutoRefresh() {
    stopAutoRefresh();
    // Refresca cada cache_ttl_secs (mínimo 60s). La cache del backend
    // evita el fetch HTTP la mayoría de las veces.
    const secs = Math.max(60, config.value.cache_ttl_secs);
    refreshHandle = setInterval(refreshTemp, secs * 1000);
  }

  function stopAutoRefresh() {
    if (refreshHandle !== null) {
      clearInterval(refreshHandle);
      refreshHandle = null;
    }
  }

  async function refreshTemp() {
    if (!config.value.enabled) return;
    try {
      currentTemp.value = await invoke<number>("get_weather_current_temp");
      tempError.value = null;
    } catch (e) {
      tempError.value = String(e);
    }
  }

  async function save() {
    const wasEnabled = config.value.enabled;
    try {
      await invoke("set_weather_config", { config: config.value });
    } catch (e) {
      console.error("save weather config:", e);
      throw e;
    }
    // Si cambió el flag enabled o el intervalo, ajustar el auto-refresh.
    if (config.value.enabled) {
      refreshTemp();
      startAutoRefresh();
    } else {
      stopAutoRefresh();
      currentTemp.value = null;
    }
  }

  async function playNow() {
    if (busy.value) return;
    busy.value = true;
    lastError.value = null;
    try {
      const phrase = await invoke<string>("play_weather_announcement");
      lastAnnouncement.value = phrase;
      // Refrescar después de reproducir para mostrar el valor actualizado.
      refreshTemp();
    } catch (e: any) {
      lastError.value = String(e);
      throw e;
    } finally {
      busy.value = false;
    }
  }

  return {
    config,
    initialized,
    lastError,
    lastAnnouncement,
    busy,
    currentTemp,
    tempError,
    init,
    save,
    playNow,
    refreshTemp,
    startAutoRefresh,
    stopAutoRefresh,
  };
});
