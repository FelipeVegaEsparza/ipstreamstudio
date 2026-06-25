<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useStreamStore } from "@/stores/stream";
import { usePlaylistsStore } from "@/stores/playlists";
import { useWeatherStore } from "@/stores/weather";
import { useRadioStore } from "@/stores/radio";
import { useThemeStore } from "@/stores/theme";
import type { StreamStatus, VoiceConfig } from "@/types/api";

const stream = useStreamStore();
const playlistsStore = usePlaylistsStore();
const weather = useWeatherStore();
const radio = useRadioStore();
const theme = useThemeStore();

const activeTab = ref<string>("general");
const voiceInterval = ref(5);
const selectedGender = ref<"Male" | "Female">("Male");
const voiceSaved = ref(false);
const selectedMicDevice = ref("");
const micDevices = ref<string[]>([]);
const micGain = ref(1.0);
const duckingLevel = ref(0.2);
const micActive = ref(false);
const micLevel = ref(0);
let unlistenStream: (() => void) | null = null;
let micInterval: ReturnType<typeof setInterval> | null = null;
const connStatus = ref<StreamStatus>("Disconnected");
const radioNameInput = ref("");
const radioSaved = ref(false);

async function toggleMic() {
  if (micActive.value) {
    await invoke("mic_stop");
    micActive.value = false;
    if (micInterval) clearInterval(micInterval);
  } else {
    try {
      await invoke("mic_start", { device: selectedMicDevice.value });
      await invoke("mic_set_gain", { gain: micGain.value });
      micActive.value = true;
      micInterval = setInterval(async () => {
        try {
          micLevel.value = await invoke<number>("mic_get_level");
        } catch (e) {
          console.warn("mic level:", e);
        }
      }, 200);
    } catch (e) {
      console.error("mic start:", e);
    }
  }
}

async function loadAll() {
  try {
    const vc = await invoke<string | null>("get_setting", { key: "voice_config" });
    if (vc) {
      const cfg = JSON.parse(vc) as VoiceConfig;
      voiceInterval.value = cfg.interval || 5;
      selectedGender.value = cfg.gender || "Male";
    }
  } catch (e) {
    console.warn("loadAll:", e);
  }
}

async function saveVoiceConfig() {
  try {
    await invoke("set_voice_config", {
      interval: voiceInterval.value,
      gender: selectedGender.value,
    });
    voiceSaved.value = true;
    setTimeout(() => voiceSaved.value = false, 2000);
  } catch (e) {
    console.error("save voice:", e);
  }
}

async function saveRadioName() {
  try {
    await radio.setName(radioNameInput.value);
    radioSaved.value = true;
    setTimeout(() => radioSaved.value = false, 2000);
  } catch (e) {
    console.error("save radio name:", e);
  }
}

function isErrorStatus(s: StreamStatus): boolean {
  return typeof s === "object" && "Error" in s;
}

async function saveStreamConfig() {
  try {
    // 1) Config pública (sin password) en la DB.
    const { password: _pw, ...cfgNoPw } = stream.config;
    await invoke("set_setting", { key: "stream_config", value: JSON.stringify(cfgNoPw) });
    // 2) Password en el vault cifrado. Es la única copia persistente.
    if (stream.passwordInput) {
      try {
        await invoke("secure_set", { key: "icecast_password", value: stream.passwordInput });
        stream.config.password = stream.passwordInput;
        stream.passwordIsLoaded = true;
      } catch (e) {
        console.warn("secure_set:", e);
      }
    }
    // Limpiar el input del form para no dejar la password en el DOM.
    stream.passwordInput = "";
    // 3) Auto-reconectar con la nueva config. El producer estaba
    //    usando el last_config anterior; este Connect lo actualiza
    //    para que las próximas canciones/voices se transmitan
    //    inmediatamente.
    await stream.connect();
  } catch (e) {
    console.error("save stream:", e);
  }
}

onMounted(async () => {
  await playlistsStore.fetchAll();
  await stream.init();
  await weather.init();
  await radio.init();
  radioNameInput.value = radio.name;
  await loadAll();
  try {
    micDevices.value = await invoke<string[]>("list_mic_devices");
  } catch (e) {
    console.warn("mic devices:", e);
  }
  unlistenStream = await listen<StreamStatus>("stream-status", (e) => {
    connStatus.value = e.payload;
  });
});

async function saveWeather() {
  try {
    await weather.save();
  } catch (e) {
    console.error("save weather:", e);
  }
}

async function testWeather() {
  try {
    await weather.playNow();
  } catch {
    // El error ya queda en weather.lastError para mostrarlo.
  }
}

async function openWeatherFolder() {
  try {
    const path = await invoke<string>("open_weather_voices_folder");
    console.log("weather voices folder:", path);
  } catch (e) {
    console.error("open weather folder:", e);
  }
}

onUnmounted(() => {
  unlistenStream?.();
  if (micInterval) clearInterval(micInterval);
});
</script>

<template>
  <div style="animation:fadeUp 0.3s ease-out">
    <h1>Configuración</h1>

    <div class="tabs">
      <button class="tab" :class="{ active: activeTab === 'general' }" @click="activeTab = 'general'">General</button>
      <button class="tab" :class="{ active: activeTab === 'voice' }" @click="activeTab = 'voice'">Voces</button>
      <button class="tab" :class="{ active: activeTab === 'stream' }" @click="activeTab = 'stream'">Streaming</button>
      <button class="tab" :class="{ active: activeTab === 'mic' }" @click="activeTab = 'mic'">Micrófono</button>
      <button class="tab" :class="{ active: activeTab === 'weather' }" @click="activeTab = 'weather'">Clima</button>
    </div>

    <div v-if="activeTab === 'general'" class="card">
      <h2>Identidad de la radio</h2>
      <div class="form-grid narrow">
        <label>Nombre de la radio
          <input
            v-model="radioNameInput"
            type="text"
            maxlength="60"
            placeholder="Ej: Radio Ipstream"
            @keyup.enter="saveRadioName"
          />
          <span class="input-hint">Se muestra centrado en la barra superior. Dejá vacío para ocultarlo.</span>
        </label>
      </div>
      <button class="btn-uniform" @click="saveRadioName">Guardar</button>
      <span v-if="radioSaved" class="saved-msg">✓ Guardado</span>
    </div>

    <div class="card" style="margin-top:0.6rem">
      <h2>Apariencia</h2>
      <div class="theme-toggle">
        <button class="btn-uniform compact" :class="{ active: theme.mode === 'dark' }" @click="theme.setMode('dark')">Oscuro</button>
        <button class="btn-uniform compact" :class="{ active: theme.mode === 'light' }" @click="theme.setMode('light')">Claro</button>
      </div>
    </div>

    <div v-if="activeTab === 'voice'" class="card">
      <h2>Locuciones</h2>
      <div class="form-grid narrow">
        <label>Voz
          <select v-model="selectedGender">
            <option value="Male">Hombre</option>
            <option value="Female">Mujer</option>
          </select>
        </label>
        <label>Intervalo (canciones)
          <input v-model.number="voiceInterval" type="number" min="1" max="50" />
        </label>
      </div>
      <p class="desc-text">Cada N canciones se anuncia la hora actual sobre la música y se envía al servidor de streaming. La configuración de voces (Hombre / Mujer) se sincroniza con el sidebar de Operador.</p>
      <button class="btn-uniform" @click="saveVoiceConfig">Guardar</button>
      <span v-if="voiceSaved" class="saved-msg">✓ Guardado</span>
    </div>

    <div v-if="activeTab === 'stream'" class="card">
      <h2>Servidor de streaming</h2>
      <div class="form-grid">
        <label>Protocolo
          <select v-model="stream.config.protocol">
            <option value="Icecast">Icecast</option>
            <option value="ShoutcastV1">Shoutcast v1</option>
            <option value="ShoutcastV2">Shoutcast v2</option>
          </select>
        </label>
        <label>Host <input v-model="stream.config.host" /></label>
        <label>Puerto <input v-model.number="stream.config.port" type="number" /></label>
        <label>Usuario <input v-model="stream.config.username" /></label>
        <label>Contraseña (cifrada)
          <input v-model="stream.passwordInput" type="password" placeholder="••••••" />
          <span class="input-hint" v-if="stream.passwordIsLoaded && !stream.passwordInput">
            ✓ Cargada del almacén seguro
          </span>
          <span class="input-hint" v-else>
            Dejá el campo vacío para conservar la contraseña actual
          </span>
        </label>
        <label>Mountpoint <input v-model="stream.config.mountpoint" /></label>
        <label>Bitrate
          <select v-model.number="stream.config.bitrate">
            <option :value="64">64 kbps</option>
            <option :value="128">128 kbps</option>
            <option :value="192">192 kbps</option>
            <option :value="320">320 kbps</option>
          </select>
        </label>
        <label>Formato
          <select v-model="stream.config.format">
            <option value="Mp3">MP3</option>
            <option value="Ogg">OGG</option>
            <option value="Aac">AAC</option>
          </select>
        </label>
      </div>
      <div class="stream-actions">
        <button class="btn-uniform" @click="stream.connect()">Conectar</button>
        <button class="btn-uniform danger" @click="stream.disconnect()">Desconectar</button>
        <button class="btn-uniform compact" @click="saveStreamConfig">Guardar</button>
        <span class="stream-status" :class="{ ok: connStatus === 'Connected', err: isErrorStatus(connStatus) }">
          {{ connStatus }}
        </span>
      </div>
    </div>

    <div v-if="activeTab === 'mic'" class="card">
      <h2>Micrófono</h2>
      <div class="form-grid narrow">
        <label>Dispositivo
          <select v-model="selectedMicDevice">
            <option value="">Por defecto</option>
            <option v-for="d in micDevices" :key="d" :value="d">{{ d }}</option>
          </select>
        </label>
        <label>Ganancia
          <input v-model.number="micGain" type="range" min="0" max="5" step="0.1" />
          <span class="input-hint">{{ Math.round(micGain * 100) }}%</span>
        </label>
        <label>Ducking
          <input v-model.number="duckingLevel" type="range" min="0" max="1" step="0.05"
            @input="(e) => invoke('set_ducking', { level: parseFloat((e.target as HTMLInputElement).value) })" />
          <span class="input-hint">{{ Math.round(duckingLevel * 100) }}%</span>
        </label>
      </div>
      <div class="mic-controls">
        <button class="btn-uniform" :class="{ 'is-on': micActive }" @click="toggleMic">
          {{ micActive ? 'Desactivar mic' : 'Activar mic' }}
        </button>
        <span class="mic-level" v-if="micActive">
          <span class="mic-level-bar" :style="{ width: micLevel * 100 + '%' }"></span>
          <span class="mic-level-text">{{ Math.round(micLevel * 100) }}%</span>
        </span>
      </div>
      <p class="desc-text">El micrófono se mezcla con la música y se envía al streaming. El control de ducking define cuánto baja la música cuando hablás. El toggle on/off también está en el topbar de Operador.</p>
    </div>

    <div v-if="activeTab === 'weather'" class="card">
      <h2>Anuncio del clima</h2>
      <p class="desc-text">
        Activa un botón en el panel del Operador que anuncia la
        temperatura actual de la ciudad configurada. La temperatura se
        trae de Open-Meteo (gratis, sin API key) y se reproduce un
        audio pregrabado de la carpeta
        <code>~/.local/share/com.simplecast.studio/voices/weather/</code>
        (mismo sistema que las locuciones de hora). Se puede
        auto-disparar cada N canciones.
      </p>
      <div class="form-grid">
        <label>Habilitado
          <input v-model="weather.config.enabled" type="checkbox" />
        </label>
        <label>Ciudad
          <input v-model="weather.config.city" placeholder="Santiago" />
        </label>
        <label>Cache temperatura (segundos)
          <input v-model.number="weather.config.cache_ttl_secs"
                 type="number" min="60" max="3600" />
          <span class="input-hint">Default 300 (5 min)</span>
        </label>
        <label>Auto-anunciar cada (canciones)
          <input v-model.number="weather.config.auto_interval"
                 type="number" min="0" />
          <span class="input-hint">0 = deshabilitado. Igual que la locución horaria.</span>
        </label>
      </div>
      <div class="stream-actions">
        <button class="btn-uniform compact" @click="saveWeather">Guardar</button>
        <button class="btn-uniform compact" @click="testWeather"
                :disabled="weather.busy">
          {{ weather.busy ? 'Reproduciendo…' : 'Probar' }}
        </button>
        <button class="btn-uniform compact" @click="openWeatherFolder"
                title="Abrir la carpeta de voces del clima en el explorador de archivos">
          📂 Abrir carpeta de audios
        </button>
        <span v-if="weather.lastAnnouncement" class="stream-status ok">
          ✓ {{ weather.lastAnnouncement }}
        </span>
      </div>
      <p v-if="weather.lastError" class="stream-status err">
        ⚠ {{ weather.lastError }}
      </p>
      <details class="voice-folder-help">
        <summary>Convención de archivos</summary>
        <ul>
          <li><code>temp_-05.mp3</code> … <code>temp_+50.mp3</code> — un archivo por temperatura, contenido a elección (ej: "veinte grados")</li>
          <li><code>intro.mp3</code> (opcional) — se reproduce antes de la temperatura</li>
          <li>Si falta el archivo de la temperatura actual, el anuncio se salta con error</li>
        </ul>
      </details>
    </div>
  </div>
</template>

<style scoped>
.tabs { display: flex; gap: 0.25rem; margin-bottom: 0.75rem; border-bottom: 1px solid var(--border); padding-bottom: 0; }
.tab { padding: 0.45rem 1rem; border: none; background: none; color: var(--text-muted); font-size: 0.82rem; font-weight: 500; cursor: pointer; border-bottom: 2px solid transparent; margin-bottom: -1px; transition: all 0.15s; }
.tab:hover { color: var(--text-secondary); }
.tab.active { color: var(--amber); border-bottom-color: var(--amber); }
.form-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0.65rem; max-width: 500px; }
.form-grid.narrow { max-width: 350px; }
.stream-actions { display: flex; align-items: center; gap: 0.5rem; margin-top: 0.65rem; }
.saved-msg { color: var(--green); font-size: 0.8rem; margin-left: 0.5rem; }
.desc-text { font-size: 0.78rem; color: var(--text-muted); margin-bottom: 0.75rem; line-height: 1.5; }
.stream-status { font-size: 0.78rem; padding: 0.15rem 0.5rem; border-radius: 4px; font-weight: 500; }
.stream-status.ok { color: var(--green); background: rgba(16,185,129,0.08); }
.stream-status.err { color: var(--red); background: rgba(239,68,68,0.08); }
.mic-controls { display: flex; align-items: center; gap: 0.75rem; margin-bottom: 0.5rem; }
.mic-level { display: flex; align-items: center; gap: 0.5rem; flex: 1; }
.mic-level-bar { height: 6px; border-radius: 3px; background: linear-gradient(90deg, var(--green), var(--amber), var(--red)); transition: width 0.15s ease; max-width: 100%; min-width: 2px; }
.mic-level-text { font-size: 0.72rem; color: var(--text-muted); min-width: 2.5rem; font-family: var(--font-mono); }
.input-hint { font-size: 0.7rem; color: var(--text-muted); text-align: right; }
.voice-folder-help { margin-top: 0.7rem; font-size: 0.75rem; color: var(--text-muted); }
.voice-folder-help summary { cursor: pointer; color: var(--text-secondary); padding: 0.2rem 0; }
.voice-folder-help ul { margin: 0.4rem 0 0 1.2rem; padding: 0; line-height: 1.5; }
.voice-folder-help code { background: var(--bg-surface); padding: 0.05rem 0.3rem; border-radius: 3px; font-size: 0.72rem; }
.voice-folder-help code { font-family: var(--font-mono); }
.theme-toggle {
  display: flex;
  gap: 0.5rem;
}
.theme-toggle .btn-uniform.active {
  border-color: var(--amber);
  color: var(--amber);
  background: var(--amber-dim);
}
</style>
