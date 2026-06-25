import { describe, it, expect } from "vitest";
import { isTimeAnnouncement, TIME_ANNOUNCEMENT_SENTINEL } from "@/types/api";
import type { Track } from "@/types/api";

function t(path: string, id = 1): Track {
  return {
    id, path, title: null, artist: null, album: null, genre: null,
    duration: null, sample_rate: null, bitrate: null,
    file_size: 0, file_format: "mp3", created_at: "",
  };
}

describe("isTimeAnnouncement", () => {
  it("returns true for sentinel path", () => {
    expect(isTimeAnnouncement(t(TIME_ANNOUNCEMENT_SENTINEL))).toBe(true);
  });

  it("returns false for normal paths", () => {
    expect(isTimeAnnouncement(t("/music/song.mp3"))).toBe(false);
    expect(isTimeAnnouncement(t(""))).toBe(false);
    expect(isTimeAnnouncement(t("/path/with/" + TIME_ANNOUNCEMENT_SENTINEL))).toBe(false);
  });

  it("sentinel is exactly the constant", () => {
    expect(TIME_ANNOUNCEMENT_SENTINEL).toBe("__TIME_ANNOUNCEMENT__");
  });
});
