# Crear el instalador .exe de Ipstream Estudio

## Comando principal

```sh
pnpm tauri build
```

Genera el instalador en `src-tauri/target/release/bundle/`. El formato depende de `tauri.conf.json > bundle.targets`. Como ya está configurado NSIS apuntando a español, vas a obtener un instalador NSIS en español.

## Prerequisitos en la máquina Windows de build

1. **Rust stable** — https://rustup.rs
2. **Node.js 20+** y **pnpm**
3. **WebView2 Runtime** — viene preinstalado en Windows 10/11; si no, se baja solo en el primer build de Tauri
4. **Visual Studio Build Tools** con el workload "Desktop development with C++"

## Pasos para construir

```powershell
# 1. Instalar deps Node
pnpm install

# 2. Compilar el frontend (vue-tsc + vite)
pnpm build

# 3. Empaquetar todo en el .exe
pnpm tauri build
```

## Dónde queda el instalador

```
src-tauri/target/release/bundle/
├── nsis/
│   └── Ipstream Estudio_0.2.0_x64-setup.exe    # instalador NSIS
└── msi/                                          # solo si lo activás
    └── ...
```

El binario pelado (sin instalador) queda en:
```
src-tauri/target/release/simple-cast-studio.exe   (~20 MB)
```

## WebView2 embebido (ya configurado)

El proyecto ya tiene `webviewInstallMode: embedBootstrapper` en `tauri.conf.json`. Eso significa que el instalador:

1. Detecta si WebView2 ya está instalado (lee el registro de Windows)
2. Si está → instala la app directo
3. Si no está → ejecuta el bootstrapper embebido (`MicrosoftEdgeWebview2Setup.exe`, ~1.8 MB extra) que descarga WebView2 desde Microsoft y después instala la app

**Requisito**: la máquina del usuario final necesita internet al momento de instalar SOLO si WebView2 no está. Windows 10 1803+ y Windows 11 ya lo traen preinstalado.

### Otras opciones (no aplicadas)

| Modo | Tamaño extra | Internet al instalar | Caso de uso |
|---|---|---|---|
| `embedBootstrapper` (actual) | ~1.8 MB | Sí | Default recomendado |
| `downloadBootstrapper` | ~1.5 MB | Sí | Variante más chica, baja el bootstrapper al instalar |
| `offlineInstaller` | ~127 MB | No | PCs sin internet confiable |
| `fixedRuntime` | ~180 MB | No | Versión específica de WebView2 embebida |
| `skip` | 0 | — | No maneja WebView2 (lo instalás a mano) |

Para cambiar el modo, editar `tauri.conf.json`:
```json
"webviewInstallMode": {
  "type": "offlineInstaller"
}
```

## Configurar MSI también (opcional)

Si querés además el `.msi` corporativo, editá `tauri.conf.json`:
```json
"targets": ["nsis", "msi"],
```

## Code signing (opcional pero importante para distribución)

Sin firma, Windows muestra "Editor desconocido" y SmartScreen puede bloquear la instalación en máquinas nuevas. Para uso interno de tu radio, podés skipearlo; para distribuir públicamente, comprá un certificado (digicert, certum, etc., desde ~USD 70/año).

Configurar en `tauri.conf.json`:
```json
"bundle": {
  "publisher": "Tu Empresa S.A.",
  "certificateFile": "C:/ruta/al/certificado.pfx",
  "certificatePassword": "tu-password"
}
```

## Variantes del build

- **Build estándar 64 bits**: `pnpm tauri build`
- **32 bits (no recomendado, dejá x64)**: `pnpm tauri build --target x86_64-pc-windows-msvc`
- **Sin instalador (binario portable)**: `pnpm tauri build --no-bundle` y mandás el `.exe` de `target/release/` con los iconos a mano
- **Build de desarrollo con DevTools**: `pnpm tauri dev`

## Cómo probarlo

1. `pnpm tauri build` en la máquina Windows
2. Copiá el `.exe` de `src-tauri/target/release/bundle/nsis/` a una VM Windows 10 limpia (sin WebView2)
3. Ejecutalo y verificá que la instalación de WebView2 se dispara antes de la de la app

Para forzar el test sin WebView2:
- Abrí "Agregar o quitar programas"
- Desinstalá "Microsoft Edge WebView2 Runtime"
- Corré el instalador
- Debería mostrar el bootstrapper de WebView2 antes de tu app

## Problemas comunes

- **`error: linking with `link.exe` failed`** → falta Visual Studio Build Tools con C++
- **`WebView2 not found`** → bajalo de https://developer.microsoft.com/en-us/microsoft-edge/webview2/
- **Antivirus borrando el .exe** → suele pasar con binarios no firmados; agregá excepción o firmá
- **El instalador no detecta instalación previa** → bumpeá la versión en `tauri.conf.json > version`
- **SmartScreen bloquea la ejecución** → sin code signing, esperá que el usuario clickee "Más información" → "Ejecutar de todas formas"

## Versionado

Cada vez que hagas un release, actualizá la versión en `tauri.conf.json`:
```json
{
  "version": "0.3.0"
}
```

El número de versión se usa para:
- El nombre del instalador (`Ipstream Estudio_0.3.0_x64-setup.exe`)
- La metadata del binario (visible en Propiedades → Detalles)
- Las comparaciones del actualizador automático si lo activás
