import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Track } from "@/types/api";

export const useQueueStore = defineStore("queue", () => {
  const tracks = ref<Track[]>([]);
  const onAirPlaylistId = ref<number | null>(null);
  const loading = ref(false);
  let unlisten: UnlistenFn | null = null;

  const isEmpty = computed(() => tracks.value.length === 0);
  const count = computed(() => tracks.value.length);

  async function setupListener() {
    if (unlisten) return;
    unlisten = await listen<Track>("track-updated", (e) => {
      const updated = e.payload;
      const idx = tracks.value.findIndex(t => t.id === updated.id);
      if (idx >= 0) {
        tracks.value[idx] = updated;
      }
    });
  }

  async function refresh() {
    loading.value = true;
    try {
      await setupListener();
      if (onAirPlaylistId.value === null) {
        onAirPlaylistId.value = await invoke<number>("get_on_air_playlist_id");
      }
      tracks.value = await invoke<Track[]>("get_on_air_tracks");
      if (onAirPlaylistId.value !== null) {
        try {
          await invoke<number>("hydrate_playlist_tracks", { playlistId: onAirPlaylistId.value });
        } catch (e) {
          console.warn("queue hydrate:", e);
        }
      }
    } catch (e) {
      console.error("queue refresh:", e);
      tracks.value = [];
    } finally {
      loading.value = false;
    }
  }

  async function append(path: string | string[]) {
    const list = Array.isArray(path) ? path : [path];
    if (list.length === 0) return;
    try {
      await invoke<number>("append_to_on_air", { paths: list });
      await refresh();
    } catch (e) {
      console.error("queue append:", e);
    }
  }

  async function insertAt(path: string, position: number) {
    try {
      await invoke("insert_on_air_at", { path, position });
      await refresh();
    } catch (e) {
      console.error("queue insertAt:", e);
    }
  }

  async function remove(trackId: number) {
    try {
      await invoke("remove_from_on_air", { trackId });
      await refresh();
    } catch (e) {
      console.error("queue remove:", e);
    }
  }

  async function reorder(trackId: number, newPosition: number) {
    try {
      await invoke("reorder_on_air", { trackId, newPosition });
      await refresh();
    } catch (e) {
      console.error("queue reorder:", e);
    }
  }

  async function clear() {
    try {
      await invoke("clear_on_air");
      await refresh();
    } catch (e) {
      console.error("queue clear:", e);
    }
  }

  async function loadPlaylist(playlistId: number) {
    try {
      await invoke<number>("load_playlist_into_on_air", { playlistId });
      await refresh();
    } catch (e) {
      console.error("queue loadPlaylist:", e);
    }
  }

  async function replaceWithPlaylist(playlistId: number) {
    try {
      await invoke<number>("replace_on_air_with_playlist", { playlistId });
      await refresh();
    } catch (e) {
      console.error("queue replaceWithPlaylist:", e);
    }
  }

  async function saveAsPlaylist(name: string, description?: string) {
    try {
      const id = await invoke<number>("save_on_air_as_playlist", {
        name,
        description: description ?? null,
      });
      return id;
    } catch (e) {
      console.error("queue saveAsPlaylist:", e);
      throw e;
    }
  }

  return {
    tracks,
    onAirPlaylistId,
    loading,
    isEmpty,
    count,
    refresh,
    append,
    insertAt,
    remove,
    reorder,
    clear,
    loadPlaylist,
    replaceWithPlaylist,
    saveAsPlaylist,
  };
});
