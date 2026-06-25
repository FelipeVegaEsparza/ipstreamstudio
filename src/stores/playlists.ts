import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { Playlist } from "@/types/api";

export const usePlaylistsStore = defineStore("playlists", () => {
  const playlists = ref<Playlist[]>([]);
  const loading = ref(false);

  async function fetchAll() {
    loading.value = true;
    try {
      playlists.value = await invoke<Playlist[]>("get_playlists");
    } catch (e) {
      console.error("playlists fetchAll:", e);
    } finally {
      loading.value = false;
    }
  }

  return { playlists, loading, fetchAll };
});
