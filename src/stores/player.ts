import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { EngineSnapshot, PlayerState, TrackInfo } from "@/types/api";

export const usePlayerStore = defineStore("player", () => {
  const _state = ref<PlayerState>("Stopped");
  const _currentTrack = ref<TrackInfo | null>(null);
  const _volume = ref(1.0);
  const _position = ref(0);
  const _queue = ref<string[]>([]);
  const _queueIndex = ref(0);
  const _musicLevel = ref(0);
  const _vuLevel = ref(0);
  const _micLevel = ref(0);
  const _loopQueue = ref(false);

  const state = computed(() => _state.value);
  const currentTrack = computed(() => _currentTrack.value);
  const volume = computed(() => _volume.value);
  const position = computed(() => _position.value);
  const queue = computed(() => _queue.value);
  const queueIndex = computed(() => _queueIndex.value);
  const musicLevel = computed(() => _musicLevel.value);
  const vuLevel = computed(() => _vuLevel.value);
  const micLevel = computed(() => _micLevel.value);
  const loopQueue = computed(() => _loopQueue.value);
  const isPlaying = computed(() => _state.value === "Playing");
  const isPaused = computed(() => _state.value === "Paused");

  function setState(s: PlayerState) {
    _state.value = s;
  }
  function setCurrentTrack(t: TrackInfo | null) {
    _currentTrack.value = t;
  }
  function applySnapshot(snap: EngineSnapshot) {
    _state.value = snap.state;
    _currentTrack.value = snap.track;
    _position.value = snap.position;
    _queue.value = snap.queue;
    _queueIndex.value = snap.queue_index;
    _musicLevel.value = snap.music_level;
    _vuLevel.value = snap.vu_level;
    _loopQueue.value = snap.loop_queue;
    _micLevel.value = snap.mic_level;
  }

  function play(path: string) {
    return invoke("play", { path });
  }
  function playIndex(index: number) {
    return invoke("play_index", { index });
  }
  function setQueue(paths: string[]) {
    return invoke("set_queue", { paths });
  }
  function pause() {
    return invoke("pause");
  }
  function resume() {
    return invoke("resume");
  }
  function stop() {
    return invoke("stop_playback");
  }
  function next() {
    return invoke("next_track");
  }
  function previous() {
    return invoke("previous_track");
  }
  function setVolume(v: number) {
    _volume.value = v;
    return invoke("set_volume", { volume: v });
  }
  function addToQueue(path: string) {
    return invoke("add_to_queue", { path });
  }
  function clearQueue() {
    return invoke("clear_queue");
  }
  function setLoopQueue(enabled: boolean) {
    _loopQueue.value = enabled;
    return invoke("set_loop_queue", { enabled });
  }

  return {
    state, currentTrack, volume, position, queue, queueIndex,
    musicLevel, vuLevel, micLevel, loopQueue, isPlaying, isPaused,
    setState, setCurrentTrack, applySnapshot,
    play, playIndex, setQueue, pause, resume, stop, next, previous, setVolume,
    addToQueue, clearQueue, setLoopQueue,
  };
});
