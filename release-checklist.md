# Checklist de release — Ipstream Estudio

Usar antes de cada release nuevo. Tildar cada item.

## Pre-build

- [ ] Cambios commiteados y pusheados al repo
- [ ] Probado localmente con `pnpm tauri dev`
- [ ] Logs limpios, sin warnings nuevos
- [ ] Changelog actualizado con los cambios de esta versión
- [ ] Decidida la versión nueva (semver):
  - Patch `0.0.X` → bugfixes, sin cambios de funcionalidad
  - Minor `0.X.0` → features nuevas, retrocompatible
  - Major `X.0.0` → cambios incompatibles (casi nunca)

## Build

- [ ] Editar `src-tauri/tauri.conf.json` → `version: "X.Y.Z"`
- [ ] Verificar que `identifier` sigue siendo `com.simplecast.studio`
- [ ] Correr `pnpm install` (por si hay deps nuevas)
- [ ] Correr `pnpm tauri build`
- [ ] Verificar que se generó el instalador en:
      `src-tauri/target/release/bundle/nsis/Ipstream-Estudio_X.Y.Z_x64-setup.exe`
- [ ] Probar el instalador localmente:
  - [ ] Doble click → instala OK
  - [ ] Abre la app, no crashea
  - [ ] Smoke test: reproducir 1 tema, conectar al streaming, desconectar
- [ ] Calcular el SHA-256 del .exe (para que los clientes verifiquen integridad):
  - [ ] Windows: `Get-FileHash .\Ipstream-Estudio_X.Y.Z_x64-setup.exe -Algorithm SHA256`
  - [ ] Linux: `sha256sum ipstream-estudio_X.Y.Z_amd64.deb`
- [ ] (Opcional) Subir el instalador a Google Drive / Dropbox para tener backup

## Subir a hosting público

- [ ] Elegir hosting (VPS propio, Google Drive, Mega, etc.)
- [ ] Subir el .exe a la URL definitiva
- [ ] Verificar que la URL descarga correctamente desde un browser limpio
- [ ] Verificar que el SHA-256 del archivo descargado coincide con el calculado

## Notificar a clientes

- [ ] Preparar el mail/WhatsApp con:
  - [ ] Asunto claro: "Ipstream Estudio X.Y.Z disponible"
  - [ ] Link de descarga (la URL del paso anterior)
  - [ ] Changelog breve (qué cambia, qué se arregla, qué se mejora)
  - [ ] Link al SHA-256 si querés que verifiquen integridad
  - [ ] Instrucciones de instalación (1 línea: "doble click, siguiente, siguiente")
  - [ ] Tu contacto para soporte
- [ ] Lista de los 45 clientes actualizada (chequear bounced mails)
- [ ] Mandar el aviso (mail o WhatsApp, según prefieran)
- [ ] Si hay un cliente piloto o de confianza, mandale a él primero y esperá 24-48h antes de mandar al resto
- [ ] Mandar al resto de la lista

## Post-release

- [ ] Anotar en tu registro interno: "Versión X.Y.Z publicada el YYYY-MM-DD, mail enviado a N clientes"
- [ ] Monitorear soporte durante la primera semana (clientes reportando problemas de upgrade)
- [ ] Si aparece un bug crítico: hotfix con patch version (X.Y.Z+1) y aviso urgente solo a los afectados
- [ ] Cerrar issues / tareas de la versión en el changelog

## Notas

- **No desinstalar la versión anterior**: el instalador NSIS detecta la versión vieja y actualiza encima. Si el operador desinstala primero, pierde la config y la base de datos.
- **Internet al instalar**: con `webviewInstallMode: embedBootstrapper`, si el operador no tiene WebView2 (raro en Win10/11 actuales), el instalador lo baja automáticamente.
- **SmartScreen**: sin cert de Windows, el primer install de cada nueva versión puede mostrar "Editor desconocido". El operador clickea "Más información" → "Ejecutar de todas formas". Solo la primera vez, después queda en excepciones.
- **Rollback**: si una versión sale mal, no hay rollback automático. Tendrías que pedirles que desinstalen la nueva e instalen la anterior manualmente. Por eso el paso del "cliente piloto primero".
