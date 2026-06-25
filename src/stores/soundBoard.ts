import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { SoundButton } from "@/types/api";

const MAX_SLOTS = 40;
const STORAGE_KEY = "sound_buttons";

function makeEmpty(): SoundButton[] {
  return Array.from({ length: MAX_SLOTS }, (_, i) => ({
    label: `Sonido ${i + 1}`,
    path: "",
    shortcut: i < 9 ? i + 1 : 0,
  }));
}

export const useSoundBoardStore = defineStore("soundBoard", () => {
  const buttons = ref<SoundButton[]>(makeEmpty());
  const loaded = ref(false);
  const saving = ref(false);
  const lastError = ref<string | null>(null);

  async function load() {
    try {
      const raw = await invoke<string | null>("get_setting", { key: STORAGE_KEY });
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          // Reemplazar completamente si es la cantidad exacta
          if (parsed.length === MAX_SLOTS) {
            buttons.value = parsed;
          } else if (parsed.length > 0) {
            // Migración: preservar datos existentes, rellenar con defaults
            const merged = makeEmpty();
            for (let i = 0; i < Math.min(parsed.length, MAX_SLOTS); i++) {
              if (parsed[i] && merged[i]) Object.assign(merged[i]!, parsed[i]!);
            }
            // Si venía de 10 slots, los nuevos (10-39) heredan shortcut 0
            buttons.value = merged;
          }
        }
      }
    } catch (e) {
      console.warn("soundBoard load:", e);
    } finally {
      loaded.value = true;
    }
  }

  async function save() {
    saving.value = true;
    lastError.value = null;
    try {
      await invoke("set_setting", {
        key: STORAGE_KEY,
        value: JSON.stringify(buttons.value),
      });
      return true;
    } catch (e) {
      lastError.value = String(e);
      return false;
    } finally {
      saving.value = false;
    }
  }

  function setPath(index: number, path: string) {
    const slot = buttons.value[index];
    if (slot) {
      slot.path = path;
      const ext = /\.(mp3|wav|ogg|flac|aac|m4a)$/i;
      const name = path.split('/').pop()?.replace(ext, '') || `Sonido ${index + 1}`;
      slot.label = name;
    }
  }

  function clearSlot(index: number) {
    const slot = buttons.value[index];
    if (slot) {
      slot.path = "";
      slot.label = `Sonido ${index + 1}`;
    }
  }

  function setLabel(index: number, label: string) {
    const slot = buttons.value[index];
    if (slot) slot.label = label;
  }

  function setShortcut(index: number, shortcut: number) {
    const slot = buttons.value[index];
    if (slot) {
      // Liberar el shortcut de cualquier otro slot que lo tenga
      if (shortcut > 0) {
        for (const b of buttons.value) {
          if (b.shortcut === shortcut) b.shortcut = 0;
        }
      }
      slot.shortcut = shortcut;
    }
  }

  async function play(index: number) {
    const slot = buttons.value[index];
    if (!slot || !slot.path) return;
    try {
      await invoke("play_sound_button", { path: slot.path });
    } catch (e) {
      console.error("soundBoard play:", e);
    }
  }

  async function pickFile(index: number) {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const file = await open({
        multiple: false,
        title: "Seleccionar archivo de sonido",
        filters: [
          { name: "Audio", extensions: ["mp3", "wav", "ogg", "flac", "aac", "m4a"] },
        ],
      });
      if (typeof file === "string") {
        setPath(index, file);
      }
    } catch (e) {
      console.error("soundBoard pickFile:", e);
    }
  }

  return {
    buttons,
    loaded,
    saving,
    lastError,
    load,
    save,
    setPath,
    clearSlot,
    setLabel,
    setShortcut,
    play,
    pickFile,
  };
});
