import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { VoiceConfig } from "@/types/api";

export const useVoiceBoardStore = defineStore("voiceBoard", () => {
  const interval = ref(5);
  const gender = ref<"Male" | "Female">("Male");
  const loaded = ref(false);
  const saving = ref(false);
  const lastError = ref<string | null>(null);

  const config = computed<VoiceConfig>(() => ({
    interval: interval.value,
    gender: gender.value,
  }));

  async function load() {
    try {
      const raw = await invoke<string | null>("get_setting", { key: "voice_config" });
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<VoiceConfig>;
        interval.value = parsed.interval || 5;
        gender.value = (parsed.gender as "Male" | "Female") || "Male";
      }
    } catch (e) {
      console.warn("voiceBoard load:", e);
    } finally {
      loaded.value = true;
    }
  }

  async function save() {
    saving.value = true;
    lastError.value = null;
    try {
      await invoke("set_voice_config", {
        interval: interval.value,
        gender: gender.value,
      });
      return true;
    } catch (e) {
      lastError.value = String(e);
      return false;
    } finally {
      saving.value = false;
    }
  }

  function setGender(g: "Male" | "Female") { gender.value = g; }
  function setInterval_(n: number) { interval.value = Math.max(1, Math.min(50, n)); }

  return {
    interval,
    gender,
    loaded,
    saving,
    lastError,
    config,
    load,
    save,
    setGender,
    setInterval: setInterval_,
  };
});
