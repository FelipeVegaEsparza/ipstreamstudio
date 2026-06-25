import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { usePlaylistsStore } from "@/stores/playlists";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

describe("playlists store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
  });

  it("fetchAll loads playlists from backend", async () => {
    invokeMock.mockResolvedValueOnce([
      { id: 1, name: "L1", is_on_air: 1 },
      { id: 2, name: "L2", is_on_air: 0 },
    ]);
    const s = usePlaylistsStore();
    await s.fetchAll();
    expect(s.playlists).toHaveLength(2);
    expect(s.playlists[1]?.name).toBe("L2");
    expect(s.loading).toBe(false);
  });

  it("fetchAll tolerates backend errors", async () => {
    invokeMock.mockRejectedValueOnce(new Error("boom"));
    const s = usePlaylistsStore();
    await s.fetchAll();
    expect(s.playlists).toEqual([]);
    expect(s.loading).toBe(false);
  });
});
