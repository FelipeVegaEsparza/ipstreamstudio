import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { useSoundBoardStore } from "@/stores/soundBoard";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

describe("soundBoard store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
  });

  it("starts with 10 empty slots", () => {
    const sb = useSoundBoardStore();
    expect(sb.buttons).toHaveLength(10);
    for (const b of sb.buttons) {
      expect(b.path).toBe("");
      expect(b.label).toMatch(/^Sonido \d+$/);
    }
  });

  it("load populates from settings", async () => {
    const stored = JSON.stringify(
      Array.from({ length: 10 }, (_, i) => ({
        label: `Custom ${i}`,
        path: i === 0 ? "/a.mp3" : "",
      })),
    );
    invokeMock.mockResolvedValueOnce(stored);
    const sb = useSoundBoardStore();
    await sb.load();
    expect(sb.buttons[0]?.path).toBe("/a.mp3");
    expect(sb.buttons[0]?.label).toBe("Custom 0");
    expect(sb.buttons[1]?.path).toBe("");
  });

  it("setPath updates path and auto-labels", () => {
    const sb = useSoundBoardStore();
    sb.setPath(0, "/music/jingle.mp3");
    expect(sb.buttons[0]?.path).toBe("/music/jingle.mp3");
    expect(sb.buttons[0]?.label).toBe("jingle");
  });

  it("clearSlot resets path and label", () => {
    const sb = useSoundBoardStore();
    sb.setPath(0, "/x.mp3");
    sb.clearSlot(0);
    expect(sb.buttons[0]?.path).toBe("");
    expect(sb.buttons[0]?.label).toBe("Sonido 1");
  });

  it("save persists to settings", async () => {
    invokeMock.mockResolvedValueOnce(undefined);
    const sb = useSoundBoardStore();
    sb.setPath(0, "/a.mp3");
    const ok = await sb.save();
    expect(ok).toBe(true);
    expect(invokeMock).toHaveBeenCalledWith(
      "set_setting",
      expect.objectContaining({
        key: "sound_buttons",
        value: expect.stringContaining('"/a.mp3"'),
      }),
    );
  });

  it("play calls backend with the slot path", async () => {
    invokeMock.mockResolvedValueOnce(undefined);
    const sb = useSoundBoardStore();
    sb.setPath(2, "/sound.mp3");
    await sb.play(2);
    expect(invokeMock).toHaveBeenCalledWith("play_sound_button", { path: "/sound.mp3" });
  });

  it("play does nothing for empty slot", async () => {
    const sb = useSoundBoardStore();
    await sb.play(0);
    expect(invokeMock).not.toHaveBeenCalled();
  });
});
