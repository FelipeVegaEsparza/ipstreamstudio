# Ipstream Estudio

**Stack:** Tauri v2 · Rust · Vue 3 + TypeScript · SQLite · rodio · Symphonia · Icecast/Shoutcast

## Project structure

```
src-tauri/          # Rust backend (Tauri v2)
  src/
    lib.rs          # Tauri entrypoint, command registrations, state management
    db/             # SQLite schema, migrations, queries (rusqlite)
    audio/          # rodio-based playback, queue, VU metering
    library/        # File scanning, ID3/metadata extraction (lofty)
    streaming/      # Icecast/Shoutcast client with auto-reconnect
    scheduler/      # Time-based event scheduler
    updater/        # Auto-update logic (placeholder)
src/                # Vue 3 + TypeScript frontend
  App.vue
  router/
  stores/           # Pinia stores (player, library, stream, etc.)
  components/
  views/            # Dashboard, Library, Playlists, Schedule, Settings
```

## Key conventions

- **Tauri commands** (`#[tauri::command]`) are the only bridge between Rust and Vue. Keep them thin — delegate to services.
- **State flows:** Rust holds playback/streaming state, emits events via `app.emit()`. Vue subscribes via `listen()`. Pinia stores cache snapshots.
- **No generated code** — avoid codegen frameworks.
- **pnpm v11** moved settings from `package.json`'s `pnpm` field to `.npmrc`. Use `.npmrc` for `only-built-dependencies` and `pnpm approve-builds --all` after first install.

## Setup

```sh
# Prerequisites: Rust stable, Node.js 20+, pnpm
sudo dnf install glib2-devel webkit2gtk4.1-devel libsoup3-devel \
  javascriptcoregtk4.1-devel dbus-devel libappindicator-gtk3-devel \
  alsa-lib-devel
pnpm install
pnpm approve-builds --all   # pnpm v11: approve native builds
pnpm tauri dev
```

## Commands

| Command | Meaning |
|---|---|
| `pnpm tauri dev` | Dev server with hot-reload + Tauri window |
| `pnpm tauri build` | Production build (binary + .deb/.rpm/.AppImage) |
| `pnpm typecheck` | `vue-tsc --noEmit` |
| `pnpm test` | Vitest (frontend) + `cargo test` (backend) |
| `pnpm test:rust` | `cargo test` only |
| `cargo check` | Quick Rust compilation check (faster than full build) |

**Order:** always run `pnpm typecheck` + `cargo check` before `pnpm tauri build`.

## Build artifacts

- Binary: `src-tauri/target/release/simple-cast-studio` (~20 MB)
- Linux packages: `src-tauri/target/release/bundle/{deb,rpm}/`
- AppImage may fail in containers/CI without FUSE (not a code issue).

## Architecture notes

- **Frontend** is a pure SPA. Tauri v2 serves the Vue build from `dist/`.
- **Audio** uses rodio (which wraps cpal) for output + Symphonia for decoding. AudioEngine runs on a background thread, commands flow via channels.
- **Streaming** uses raw TCP + HTTP for Icecast (SOURCE), Shoutcast v1 (GET/admin.cgi), and Shoutcast v2 (PUT). Auto-reconnect with exponential backoff (1s → 120s max).
- **Scheduler** evaluates stored events every ~500ms. Supports daily/weekly/monthly/once repeats.
- **Weather announcements** (locución del clima) fetch current temperature from [Open-Meteo](https://open-meteo.com) (free, no API key) and play a pre-recorded MP3 from `voices/weather/`. Same pattern as time announcements (no TTS at runtime). Configured per-city with auto-fire every N songs. The `intro.mp3` (optional) plays before the temperature file.
- **Tauri managed state:** `Arc<Database>`, `Arc<AudioEngine>`, `Streamer`, `Scheduler`.

## Testing quirks

- Integration tests need a running Icecast server or mock. Prefer mock-first for CI.
- SQLite tests should use `:memory:` databases via `Database::new_in_memory()`.
- Audio testing is hardware-dependent — wrap rodio/Symphonia in traits for test fakes.

## Platform-specific

- **Linux:** Requires `alsa-lib-devel` in addition to WebKit/Soup deps.
- **Windows:** Tauri v2 uses WebView2 (shipped with Windows 10+). Bundler creates MSI.
- **macOS:** Notarization required for distribution outside Mac App Store.

## Constraints

- **Stability over features.** Must run 24/7 for months.
- **Never hardcode credentials.** Icecast/Shoutcast passwords go in encrypted storage.
- **Log everything** to rotating files. Timestamps on every connect/disconnect and scheduler event.

## Weather voices (pre-recorded audio)

La locución del clima usa archivos MP3 pregrabados del usuario, mismo patrón que las voces de hora. Sin TTS en runtime, sin red, sin dependencias pesadas.

**Convención de archivos** en `~/.local/share/com.simplecast.studio/voices/weather/`:

- `temp_NN.mp3` — un archivo por temperatura, NN = entero con signo zero-padded (rango `-50..=50`, 101 archivos).
  Ejemplos: `temp_-05.mp3`, `temp_00.mp3`, `temp_+20.mp3`, `temp_+50.mp3`.
  Contenido esperado: el número + "grados" (vos decidís qué dice adentro, ej: "veinte grados").
- `intro.mp3` (opcional) — se reproduce antes del archivo de temperatura si existe.

**Cómo se cargan**: en el primer arranque, `init_voices` copia los archivos bundled en `src-tauri/resources/voices/weather/` al directorio de runtime. Como el bundle empieza vacío (solo el `.gitkeep`), el usuario graba los MP3s a mano y los mete en la carpeta.

**Atajo para abrir la carpeta**: en Configuración → Clima, botón "📂 Abrir carpeta de audios" (`open_weather_voices_folder` ejecuta `xdg-open`/`open`/`explorer` según SO).

**Si falta un archivo**: el botón "Temperatura" muestra un modal de error indicando el archivo faltante y la ruta esperada. El `auto_interval` se respeta igual, pero el error va al log.

**Cambio de ciudad o intervalo**: editar en Configuración → Clima. El `auto_interval` requiere reiniciar la app para aplicarse (el audio engine lee la config al startup).
