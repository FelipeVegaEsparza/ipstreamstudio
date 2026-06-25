import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Track } from "@/types/api";

export const usePlaylistStore = defineStore("playlist", () => {
  const tracks = ref<Track[]>([]);
  const loading = ref(false);
  const currentId = ref<number | null>(null);
  let unlisten: UnlistenFn | null = null;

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

  async function load(id: number) {
    currentId.value = id;
    loading.value = true;
    try {
      await setupListener();
      tracks.value = await invoke<Track[]>("get_playlist_tracks", { playlistId: id });
      // Hidratar en background los tracks sin metadatos.
      try {
        await invoke<number>("hydrate_playlist_tracks", { playlistId: id });
      } catch (e) {
        console.warn("hydrate:", e);
      }
    } catch (e) {
      console.error("playlist load:", e);
      tracks.value = [];
    } finally {
      loading.value = false;
    }
  }

  async function clearDetail() {
    currentId.value = null;
    tracks.value = [];
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  }

  async function appendPaths(paths: string[]) {
    if (currentId.value === null || paths.length === 0) return;
    try {
      await invoke<number>("append_paths_to_playlist", {
        playlistId: currentId.value,
        paths,
      });
      await load(currentId.value);
    } catch (e) {
      console.error("playlist appendPaths:", e);
    }
  }

  async function remove(trackId: number) {
    if (currentId.value === null) return;
    try {
      await invoke("remove_track_from_playlist", {
        playlistId: currentId.value,
        trackId,
      });
      await load(currentId.value);
    } catch (e) {
      console.error("playlist remove:", e);
    }
  }

  async function reorder(trackId: number, newPosition: number) {
    if (currentId.value === null) return;
    // Optimista: reordenar localmente primero para feedback instantáneo.
    const idx = tracks.value.findIndex(t => t.id === trackId);
    if (idx < 0) return;
    const target = Math.max(0, Math.min(newPosition, tracks.value.length - 1));
    if (idx === target) return;
    const next = tracks.value.slice();
    const [moved] = next.splice(idx, 1);
    if (!moved) return;
    next.splice(target, 0, moved);
    tracks.value = next;
    try {
      await invoke("reorder_playlist_track", {
        playlistId: currentId.value,
        trackId,
        newPosition: target,
      });
      // Recargar desde la DB para confirmar persistencia.
      await load(currentId.value);
    } catch (e) {
      console.error("playlist reorder:", e);
      // Revertir si falla.
      await load(currentId.value);
    }
  }

  return { tracks, loading, currentId, load, clearDetail, appendPaths, remove, reorder };
});
