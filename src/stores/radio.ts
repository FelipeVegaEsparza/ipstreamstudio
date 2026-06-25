import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

const SETTING_KEY = "radio_name";

export const useRadioStore = defineStore("radio", () => {
  const name = ref("");
  const initialized = ref(false);

  async function init() {
    if (initialized.value) return;
    initialized.value = true;
    try {
      const saved = await invoke<string | null>("get_setting", { key: SETTING_KEY });
      if (saved) name.value = saved;
    } catch (e) {
      console.warn("radio init:", e);
    }
  }

  async function setName(value: string) {
    const trimmed = value.trim();
    name.value = trimmed;
    try {
      await invoke("set_setting", { key: SETTING_KEY, value: trimmed });
    } catch (e) {
      console.error("radio setName:", e);
    }
  }

  return { name, initialized, init, setName };
});
