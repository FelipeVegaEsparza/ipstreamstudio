import { describe, it, expect, beforeEach, vi } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { useVoiceBoardStore } from "@/stores/voiceBoard";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

describe("voiceBoard store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
  });

  it("starts with defaults", () => {
    const vb = useVoiceBoardStore();
    expect(vb.interval).toBe(5);
    expect(vb.gender).toBe("Male");
    expect(vb.config).toEqual({ interval: 5, gender: "Male" });
  });

  it("load populates from settings", async () => {
    invokeMock.mockResolvedValueOnce(JSON.stringify({ interval: 7, gender: "Female" }));
    const vb = useVoiceBoardStore();
    await vb.load();
    expect(vb.interval).toBe(7);
    expect(vb.gender).toBe("Female");
  });

  it("setInterval clamps to 1-50", () => {
    const vb = useVoiceBoardStore();
    vb.setInterval(0); expect(vb.interval).toBe(1);
    vb.setInterval(99); expect(vb.interval).toBe(50);
    vb.setInterval(10); expect(vb.interval).toBe(10);
  });

  it("setGender updates gender", () => {
    const vb = useVoiceBoardStore();
    vb.setGender("Female");
    expect(vb.gender).toBe("Female");
  });

  it("save calls backend with current config", async () => {
    invokeMock.mockResolvedValueOnce(undefined);
    const vb = useVoiceBoardStore();
    vb.setInterval(8);
    vb.setGender("Female");
    const ok = await vb.save();
    expect(ok).toBe(true);
    expect(invokeMock).toHaveBeenCalledWith("set_voice_config", {
      interval: 8,
      gender: "Female",
    });
  });
});
