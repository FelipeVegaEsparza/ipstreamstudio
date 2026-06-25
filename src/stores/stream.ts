import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { StreamConfig, StreamStatus, VoiceConfig } from "@/types/api";

const DEFAULTS: StreamConfig = {
  host: "localhost",
  port: 8000,
  username: "source",
  password: "",
  mountpoint: "/live",
  protocol: "Icecast",
  bitrate: 128,
  format: "Mp3",
};

/**
 * Fuente de verdad de la password de streaming: el vault cifrado del backend
 * (`secure_get`/`secure_set`). NO se persiste en la DB SQLite ni en
 * localStorage para evitar leakage en backups o DevTools.
 */
const SECURE_KEY = "icecast_password";
const SETTING_KEY = "stream_config";

export const useStreamStore = defineStore("stream", () => {
  const status = ref<StreamStatus>("Disconnected");
  const config = ref<StreamConfig>({ ...DEFAULTS });
  /// Input bindable del formulario en Settings.vue. El usuario lo tipea
  /// libremente; al "Guardar" o "Conectar" se promueve a `config.password`
  /// y (si se guarda) al vault.
  const passwordInput = ref("");
  /// True si el vault tiene una password cargada (se muestra en la UI).
  const passwordIsLoaded = ref(false);
  const initialized = ref(false);

  async function init() {
    if (initialized.value) return;
    initialized.value = true;
    try {
      // 1) Config pública desde la DB (sin password).
      const saved = await invoke<string | null>("get_setting", { key: SETTING_KEY });
      if (saved) {
        const parsed = JSON.parse(saved) as Partial<StreamConfig>;
        const { password: _ignored, ...rest } = parsed;
        config.value = { ...DEFAULTS, ...rest, password: "" };
      }
      // 2) Password desde el vault cifrado.
      await loadPasswordFromVault();
    } catch (e) {
      console.warn("stream init:", e);
    }
  }

  async function loadPasswordFromVault() {
    try {
      const pw = await invoke<string | null>("secure_get", { key: SECURE_KEY });
      if (pw) {
        config.value.password = pw;
        passwordIsLoaded.value = true;
      }
    } catch (e) {
      console.warn("loadPasswordFromVault:", e);
    }
  }

  function setStatus(s: StreamStatus) {
    status.value = s;
  }

  async function setVoiceConfig(vc: VoiceConfig) {
    try {
      await invoke("set_voice_config", { interval: vc.interval, gender: vc.gender });
    } catch (e) {
      console.error("set_voice_config:", e);
    }
  }

  /**
   * Resuelve la password efectiva para una conexión:
   * 1. Si el usuario tipeó algo en el form (`passwordInput`), es eso.
   * 2. Si no, usa la que ya está en memoria (poblada por init()).
   * 3. Si no hay nada en memoria, intenta una vez más desde el vault.
   */
  async function resolvePasswordForConnect(): Promise<string> {
    if (passwordInput.value) {
      return passwordInput.value;
    }
    if (config.value.password) {
      return config.value.password;
    }
    await loadPasswordFromVault();
    return config.value.password;
  }

  async function connect() {
    const password = await resolvePasswordForConnect();
    if (!password) {
      throw new Error(
        "No hay contraseña configurada. Abrí Configuración → Streaming, escribí la contraseña y presioná Guardar."
      );
    }
    const cfg: StreamConfig = { ...config.value, password };
    return invoke("stream_connect", { config: cfg });
  }

  function disconnect() {
    return invoke("stream_disconnect");
  }

  return {
    status,
    config,
    passwordInput,
    passwordIsLoaded,
    init,
    setStatus,
    setVoiceConfig,
    connect,
    disconnect,
  };
});
