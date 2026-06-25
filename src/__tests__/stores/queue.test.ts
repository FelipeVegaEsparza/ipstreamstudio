import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { useQueueStore } from "@/stores/queue";

const invokeMock = vi.fn().mockResolvedValue(0);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

describe("queue store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
  });

  it("refresh fetches on-air playlist and tracks", async () => {
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([
      { id: 10, path: "/a.mp3", title: "A" },
      { id: 11, path: "/b.mp3", title: "B" },
    ]);
    const q = useQueueStore();
    await q.refresh();
    expect(q.tracks).toHaveLength(2);
    expect(q.onAirPlaylistId).toBe(1);
    expect(q.isEmpty).toBe(false);
  });

  it("append calls backend and refreshes", async () => {
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }]);
    const q = useQueueStore();
    await q.refresh();
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }, { id: 11, path: "/b.mp3" }]);
    await q.append("/b.mp3");
    expect(invokeMock).toHaveBeenCalledWith("append_to_on_air", { paths: ["/b.mp3"] });
    expect(q.tracks).toHaveLength(2);
  });

  it("remove delegates to backend", async () => {
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }, { id: 11, path: "/b.mp3" }]);
    const q = useQueueStore();
    await q.refresh();
    invokeMock.mockResolvedValueOnce(undefined);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }]);
    await q.remove(11);
    expect(invokeMock).toHaveBeenCalledWith("remove_from_on_air", { trackId: 11 });
    expect(q.tracks).toHaveLength(1);
  });

  it("saveAsPlaylist returns new id", async () => {
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }, { id: 11, path: "/b.mp3" }]);
    const q = useQueueStore();
    await q.refresh();
    invokeMock.mockResolvedValueOnce(42);
    const id = await q.saveAsPlaylist("Mi lista", "desc");
    expect(id).toBe(42);
    expect(invokeMock).toHaveBeenCalledWith("save_on_air_as_playlist", {
      name: "Mi lista",
      description: "desc",
    });
  });

  it("insertAt forwards path and position to backend (including time-announcement sentinel)", async () => {
    invokeMock.mockResolvedValueOnce(1);
    invokeMock.mockResolvedValueOnce([{ id: 10, path: "/a.mp3" }]);
    const q = useQueueStore();
    await q.refresh();
    invokeMock.mockResolvedValueOnce(undefined);
    invokeMock.mockResolvedValueOnce([
      { id: 10, path: "/a.mp3" },
      { id: 99, path: "__TIME_ANNOUNCEMENT__" },
    ]);
    await q.insertAt("__TIME_ANNOUNCEMENT__", 1);
    expect(invokeMock).toHaveBeenCalledWith("insert_on_air_at", {
      path: "__TIME_ANNOUNCEMENT__",
      position: 1,
    });
    expect(q.tracks).toHaveLength(2);
    expect(q.tracks[1]?.path).toBe("__TIME_ANNOUNCEMENT__");
  });
});
