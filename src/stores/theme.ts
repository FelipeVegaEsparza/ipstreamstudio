import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";

export type ThemeMode = "dark" | "light";

const SETTING_KEY = "theme_mode";

export const useThemeStore = defineStore("theme", () => {
  const mode = ref<ThemeMode>("dark");
  const initialized = ref(false);

  function applyToDom(m: ThemeMode) {
    const root = document.documentElement;
    if (m === "light") root.classList.add("light");
    else root.classList.remove("light");
  }

  async function init() {
    if (initialized.value) return;
    initialized.value = true;
    try {
      const saved = await invoke<string | null>("get_setting", { key: SETTING_KEY });
      if (saved === "light" || saved === "dark") mode.value = saved;
    } catch (e) {
      console.warn("theme init:", e);
    }
    applyToDom(mode.value);
  }

  async function setMode(next: ThemeMode) {
    if (next === mode.value) return;
    mode.value = next;
    applyToDom(next);
    try {
      await invoke("set_setting", { key: SETTING_KEY, value: next });
    } catch (e) {
      console.error("theme setMode:", e);
    }
  }

  function toggle() {
    setMode(mode.value === "dark" ? "light" : "dark");
  }

  watch(mode, (m) => applyToDom(m));

  return { mode, initialized, init, setMode, toggle };
});
