import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { useFileBrowserStore } from "@/stores/fileBrowser";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

describe("fileBrowser store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
  });

  it("restores path from settings", async () => {
    invokeMock.mockResolvedValueOnce("/music/rock");
    const fb = useFileBrowserStore();
    await fb.restoreFromSettings();
    expect(fb.currentPath).toBe("/music/rock");
  });

  it("refreshes entries from backend", async () => {
    // navigateTo -> refresh(): list_directory first, then set_setting
    invokeMock
      .mockResolvedValueOnce([
        { name: "Music", path: "/home/Music", is_dir: true, is_audio: false },
        { name: "a.mp3", path: "/home/a.mp3", is_dir: false, is_audio: true },
      ])
      .mockResolvedValueOnce(undefined);
    const fb = useFileBrowserStore();
    await fb.navigateTo("/home");
    expect(fb.entries).toHaveLength(2);
    expect(fb.entries[0]?.is_dir).toBe(true);
  });

  it("goUp moves to parent", async () => {
    invokeMock.mockResolvedValueOnce("/home/user/music");
    const fb = useFileBrowserStore();
    await fb.navigateTo("/home/user/music");
    fb.currentPath = "/home/user/music";
    fb.goUp();
    expect(fb.currentPath).toBe("/home/user");
  });

  it("does not expose import state after refactor", () => {
    const fb = useFileBrowserStore();
    expect((fb as unknown as { lastImportCount?: unknown }).lastImportCount).toBeUndefined();
    expect((fb as unknown as { importCurrent?: unknown }).importCurrent).toBeUndefined();
  });
});
