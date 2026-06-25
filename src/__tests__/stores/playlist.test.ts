import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { usePlaylistStore } from "@/stores/playlist";

const invokeMock = vi.fn().mockResolvedValue(0);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const listenMock = vi.fn().mockResolvedValue(() => {});
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

describe("playlist store (detail)", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
    listenMock.mockClear();
  });

  it("load fetches tracks and triggers background hydration", async () => {
    invokeMock
      .mockResolvedValueOnce([{ id: 10, path: "/a.mp3", file_format: "mp3" }])
      .mockResolvedValueOnce(1);
    const s = usePlaylistStore();
    await s.load(1);
    expect(s.tracks).toHaveLength(1);
    expect(s.currentId).toBe(1);
    expect(invokeMock).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 1 });
    expect(invokeMock).toHaveBeenCalledWith("hydrate_playlist_tracks", { playlistId: 1 });
  });

  it("appendPaths forwards to backend and reloads", async () => {
    invokeMock
      .mockResolvedValueOnce([{ id: 1, path: "/x" }])
      .mockResolvedValueOnce(2)
      .mockResolvedValueOnce([{ id: 1, path: "/x" }, { id: 2, path: "/y" }]);
    const s = usePlaylistStore();
    await s.load(1);
    invokeMock.mockReset();
    invokeMock
      .mockResolvedValueOnce(1)
      .mockResolvedValueOnce([{ id: 1, path: "/x" }, { id: 2, path: "/y" }]);
    await s.appendPaths(["/y"]);
    expect(invokeMock).toHaveBeenCalledWith("append_paths_to_playlist", {
      playlistId: 1,
      paths: ["/y"],
    });
    expect(s.tracks).toHaveLength(2);
  });

  it("clearDetail resets state and detaches listener", async () => {
    invokeMock.mockResolvedValueOnce([]);
    const s = usePlaylistStore();
    await s.load(1);
    await s.clearDetail();
    expect(s.tracks).toEqual([]);
    expect(s.currentId).toBeNull();
  });

  it("reorder reorders locally (optimistic) and calls backend", async () => {
    invokeMock
      .mockResolvedValueOnce([
        { id: 1, path: "/a", file_format: "mp3" },
        { id: 2, path: "/b", file_format: "mp3" },
        { id: 3, path: "/c", file_format: "mp3" },
      ])
      .mockResolvedValueOnce(0);
    const s = usePlaylistStore();
    await s.load(1);
    invokeMock.mockReset();
    // El reorder llama invoke("reorder_playlist_track", ...) y luego load()
    // que llama invoke("get_playlist_tracks", ...) e invoke("hydrate_playlist_tracks", ...).
    invokeMock
      .mockResolvedValueOnce(undefined) // reorder
      .mockResolvedValueOnce([            // get_playlist_tracks (post-reorder reload)
        { id: 2, path: "/b", file_format: "mp3" },
        { id: 3, path: "/c", file_format: "mp3" },
        { id: 1, path: "/a", file_format: "mp3" },
      ])
      .mockResolvedValueOnce(0); // hydrate
    await s.reorder(1, 2);
    expect(invokeMock).toHaveBeenCalledWith("reorder_playlist_track", {
      playlistId: 1,
      trackId: 1,
      newPosition: 2,
    });
    expect(s.tracks.map(t => t.id)).toEqual([2, 3, 1]);
  });

  /// Reorder "rollback": el backend rechaza (lanza error) y la UI revierte
  /// al estado original con un load fresh.
  it("reorder rolls back on backend error", async () => {
    invokeMock
      .mockResolvedValueOnce([
        { id: 1, path: "/a", file_format: "mp3" },
        { id: 2, path: "/b", file_format: "mp3" },
        { id: 3, path: "/c", file_format: "mp3" },
      ])
      .mockResolvedValueOnce(0);
    const s = usePlaylistStore();
    await s.load(1);
    invokeMock.mockReset();
    // El backend tira error, luego load() recarga desde la DB.
    invokeMock
      .mockRejectedValueOnce(new Error("db error"))
      .mockResolvedValueOnce([{ id: 1, path: "/a" }, { id: 2, path: "/b" }, { id: 3, path: "/c" }])
      .mockResolvedValueOnce(0);
    await s.reorder(1, 2);
    expect(s.tracks.map(t => t.id)).toEqual([1, 2, 3]);
  });

  /// Caso típico: el usuario arrastra de 0 a 1. El view le pasa idx=1
  /// directo al store. El reorder optimista deja [B, A, C].
  it("reorder from idx 0 to 1 (drop on row 1)", async () => {
    invokeMock
      .mockResolvedValueOnce([
        { id: 1, path: "/a", file_format: "mp3" },
        { id: 2, path: "/b", file_format: "mp3" },
        { id: 3, path: "/c", file_format: "mp3" },
      ])
      .mockResolvedValueOnce(0);
    const s = usePlaylistStore();
    await s.load(1);
    invokeMock.mockReset();
    invokeMock
      .mockResolvedValueOnce(undefined) // reorder
      .mockResolvedValueOnce([{ id: 2, path: "/b" }, { id: 1, path: "/a" }, { id: 3, path: "/c" }])
      .mockResolvedValueOnce(0);
    await s.reorder(1, 1);
    expect(invokeMock).toHaveBeenCalledWith("reorder_playlist_track", {
      playlistId: 1,
      trackId: 1,
      newPosition: 1,
    });
    expect(s.tracks.map(t => t.id)).toEqual([2, 1, 3]);
  });

  it("reorder to same index is a no-op", async () => {
    invokeMock
      .mockResolvedValueOnce([
        { id: 1, path: "/a", file_format: "mp3" },
        { id: 2, path: "/b", file_format: "mp3" },
      ])
      .mockResolvedValueOnce(0);
    const s = usePlaylistStore();
    await s.load(1);
    invokeMock.mockReset();
    await s.reorder(1, 0);
    expect(invokeMock).not.toHaveBeenCalled();
    expect(s.tracks.map(t => t.id)).toEqual([1, 2]);
  });
});
