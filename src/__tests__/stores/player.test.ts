import { describe, it, expect, beforeEach } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { usePlayerStore } from "@/stores/player";
import type { EngineSnapshot } from "@/types/api";

describe("player store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("starts in Stopped state", () => {
    const p = usePlayerStore();
    expect(p.state).toBe("Stopped");
    expect(p.isPlaying).toBe(false);
  });

  it("applies engine snapshot", () => {
    const p = usePlayerStore();
    const snap: EngineSnapshot = {
      state: "Playing",
      track: { path: "/x.mp3", title: "X", duration: 200, position: 30 },
      position: 30,
      queue: ["/x.mp3", "/y.mp3"],
      queue_index: 0,
      vu: { bands: [] },
      vu_level: 0.5,
      music_level: 0.4,
      mic_level: 0,
      loop_queue: false,
    };
    p.applySnapshot(snap);
    expect(p.state).toBe("Playing");
    expect(p.isPlaying).toBe(true);
    expect(p.currentTrack?.title).toBe("X");
    expect(p.position).toBe(30);
    expect(p.musicLevel).toBe(0.4);
  });

  it("isPlaying is true only when state is Playing", () => {
    const p = usePlayerStore();
    p.applySnapshot({
      state: "Playing",
      track: null,
      position: 0,
      queue: [],
      queue_index: 0,
      vu: { bands: [] },
      vu_level: 0,
      music_level: 0,
      mic_level: 0,
      loop_queue: false,
    });
    expect(p.isPlaying).toBe(true);
    p.applySnapshot({
      state: "Paused",
      track: null,
      position: 0,
      queue: [],
      queue_index: 0,
      vu: { bands: [] },
      vu_level: 0,
      music_level: 0,
      mic_level: 0,
      loop_queue: false,
    });
    expect(p.isPaused).toBe(true);
    expect(p.isPlaying).toBe(false);
  });
});
