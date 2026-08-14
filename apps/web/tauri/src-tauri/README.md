# Tauri / Mobile Frontend

This crate wraps the shared web client that lives in `src`. There is a
single Vite build that runs identically for web, desktop, iOS, and Android — the
platform is detected at runtime via `getPlatform()` rather than baked into the
bundle.

## Running in development

```sh
# Desktop shell (macOS/Linux/Windows)
cargo tauri dev

# iOS simulator
cargo tauri ios dev

# Android emulator
cargo tauri android dev
```

The `beforeDevCommand` is `just dev-tauri`, which runs `bun run dev` against the
single `vite.config.ts`.

You can override the dev server host for devices/emulators by exporting
`TAURI_DEV_HOST` before running `cargo tauri …`.

## Building bundles

```sh
# Desktop bundle
cargo tauri build

# iOS / Android release artifacts
cargo tauri ios build
cargo tauri android build
```

The `beforeBuildCommand` is `just build-tauri`, which runs `bun run build` and
emits the frontend into `dist`. Tauri then packages that output
according to `tauri.conf.json`.

### Windows x64 (Docker)

The supported Windows release build is cross-compiled in Docker, so Bun,
LLVM, NSIS, the Windows SDK, and Rust build dependencies never need to be
installed on the host:

```sh
tooling/scripts/build-windows-desktop.sh
```

The command writes a Windows 10/11 x64 NSIS installer and its SHA-256 checksum
to `artifacts/windows/`. The installer is per-user (no administrator prompt),
registers the `macro://` deep-link scheme, and carries the WebView2 bootstrapper
for machines where the runtime is missing or too old.

Release CI runs the same Docker build alongside AppImage and DMG builds. To
code-sign the Windows executable and installer, configure both secrets before
building:

```sh
export WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64="$(base64 -w0 certificate.p12)"
export WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD='certificate password'
tooling/scripts/build-windows-desktop.sh
```

On macOS, use `base64 < certificate.p12 | tr -d '\n'` because the system
`base64` command does not support `-w`. If the signing variables are absent,
the build remains usable but unsigned and Windows SmartScreen may warn users.

The application code is shared with every other client. Windows uses the same
Tauri HTTP and replay-capable WebSocket plugins, GraphQL cache, authentication,
bundle updater, and collaboration protocol as Linux and macOS; only packaging
and OS integration are platform-specific.

## Platform aware UI

Use the helpers in `@core/util/platform` (`isTauri()`, `getPlatform()`,
`isMobilePlatform()`, etc.) anywhere you need to branch behaviour, register
extra routes, or mount native-only UI. Pair those checks with the
`MaybeTauriProvider` from `@macro/tauri` to keep native-specific wiring
localized while rendering everything through the shared `src` entry
point.
