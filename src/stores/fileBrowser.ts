import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { DirEntry } from "@/types/api";

const SIDEBAR_KEY = "ipstream-sidebar-collapsed";

export const useFileBrowserStore = defineStore("fileBrowser", () => {
  const currentPath = ref("/home");
  const entries = ref<DirEntry[]>([]);
  const loading = ref(false);

  // Sidebar colapsable. Persistido en localStorage. Auto-colapsa en pantallas angostas.
  const sidebarCollapsed = ref(loadInitialCollapsed());
  watch(sidebarCollapsed, (v) => {
    try { localStorage.setItem(SIDEBAR_KEY, JSON.stringify(v)); } catch { /* noop */ }
  });

  function toggleSidebar() { sidebarCollapsed.value = !sidebarCollapsed.value; }

  function loadInitialCollapsed(): boolean {
    try {
      const stored = localStorage.getItem(SIDEBAR_KEY);
      if (stored !== null) return JSON.parse(stored) as boolean;
    } catch { /* noop */ }
    return typeof window !== "undefined" && window.innerWidth < 1280;
  }

  async function navigateTo(path: string) {
    if (!path) return;
    currentPath.value = path;
    await refresh();
  }

  async function refresh() {
    if (!currentPath.value) return;
    loading.value = true;
    try {
      entries.value = await invoke<DirEntry[]>("list_directory", {
        path: currentPath.value,
      });
      await invoke("set_setting", {
        key: "last_dir",
        value: currentPath.value,
      });
    } catch (e) {
      console.warn("fileBrowser refresh:", e);
      entries.value = [];
    } finally {
      loading.value = false;
    }
  }

  function goUp() {
    const p = currentPath.value.replace(/\/+$/, "");
    const parent = p.substring(0, p.lastIndexOf("/")) || "/";
    navigateTo(parent);
  }

  async function restoreFromSettings() {
    try {
      const home = await invoke<string | null>("get_setting", {
        key: "last_dir",
      });
      if (home) currentPath.value = home;
    } catch {
      // noop
    }
  }

  return {
    currentPath,
    entries,
    loading,
    sidebarCollapsed,
    toggleSidebar,
    navigateTo,
    refresh,
    goUp,
    restoreFromSettings,
  };
});
