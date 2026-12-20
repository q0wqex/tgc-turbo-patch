# tgc-turbo-patch

[Русский](#русский) | [English](#english)

---

## Русский

Кроссплатформенный патч производительности для **Tortuga Game Club** (Windows, macOS, Linux) на чистом Rust. Не изменяет ни один игровой `.swf` файл.

### Что исправляет патч

1. **Сломанное HTTPS-кэширование в `main.js`:**
   Tortuga Game Club перехватывает все `https://` запросы через `protocol.interceptStreamProtocol('https', ...)` и отправляет их обычным `https.get(...)`, полностью обходя дисковый кэш Chromium.
   `tgc-turbo-patch` добавляет отдельный SSD-кэш (`SwfFastCache` в папке данных приложения) для статических ресурсов `cdn-sp.tortugasocial.com` (`.swf`, `.jpg`, `.png`, `.mp3`, `.xml`, `.json`), оставляя `resourceVersionStandalone.json`, `crossdomain.xml` и авторизацию живыми.
2. **HTTP Keep-Alive (`maxSockets: 16`) и тихие логи:**
   Убирает лишние TCP+TLS рукопожатия при каждой загрузке ресурсов и спам GET-запросов в `system.log`.
3. **Аппаратный вывод Flash (`wmode: "direct"`):**
   Меняет `wmode:"transparent"` → `wmode:"direct"` в бандлах `dist/main-es*.js`, чтобы Adobe Pepper Flash выводил картинку напрямую через GPU вместо копирования альфа-буфера через CPU.
4. **GPU-флаги Chromium + `mms.cfg` (+ приоритет GPU в Windows):**
   Включает GPU-растеризацию, zero-copy, аппаратный 2D-canvas, отключает троттлинг фоновых таймеров, увеличивает `--max-old-space-size=4096`, выставляет `OverrideGPUValidation=1` в `mms.cfg` и (на Windows) высокую производительность GPU в реестре DirectX. По умолчанию форсирует `device-scale-factor=1` (можно отключить флагом `--keep-dpi`).

### Использование

1. Скачайте готовый бинарник для вашей ОС из [Releases](https://github.com/q0wqex/tgc-turbo-patch/releases).
2. Закройте **Tortuga Game Club**.
3. Запустите:

```bash
tgc-turbo-patch
```

Оригинальный `app.asar` всегда сохраняется рядом как `app.asar.bak`.

### Флаги

| Флаг | Описание |
|---|---|
| `--asar <PATH>` | Указать свой путь к `app.asar` |
| `--keep-dpi` | Не форсировать `device-scale-factor=1` (полезно для 4K / Retina) |
| `--keep-wmode` | Оставить `wmode:"transparent"` вместо `wmode:"direct"` |
| `--restore` | Восстановить оригинальный `app.asar` из `app.asar.bak` и откатить твики |
| `--clear-cache` | Удалить папку кэша `SwfFastCache` |

### Совет для Windows
На гибридных процессорах Intel (P + E ядра) дополнительно можно закрепить `Tortuga Game Club.exe` на быстрых P-ядрах с приоритетом `High` через **System Informer** или **Process Lasso**. На Windows также полезно добавить папку кэша `SwfFastCache` и папку установки лаунчера в исключения Защитника Windows.

### Сборка из исходников

```bash
cargo build --release
```

---

## English

Cross-platform performance patch for **Tortuga Game Club** (Windows, macOS, Linux) written in pure Rust. Does not modify any game `.swf` files.

### What it fixes

1. **Broken HTTPS caching in `main.js`:**
   Tortuga Game Club intercepts all `https://` requests with `protocol.interceptStreamProtocol('https', ...)` and forwards them via plain `https.get(...)`, bypassing Chromium's disk cache completely.
   `tgc-turbo-patch` adds a dedicated SSD cache (`SwfFastCache` in `userData`) for `cdn-sp.tortugasocial.com` static assets (`.swf`, `.jpg`, `.png`, `.mp3`, `.xml`, `.json`), while keeping `resourceVersionStandalone.json`, `crossdomain.xml`, and authentication requests live.
2. **HTTP Keep-Alive (`maxSockets: 16`) & quiet logging:**
   Eliminates repeated TCP+TLS handshakes on every asset load and removes per-request `system.log` spam.
3. **Hardware Flash output (`wmode: "direct"`):**
   Switches `wmode:"transparent"` → `wmode:"direct"` in `dist/main-es*.js` bundles so Adobe Pepper Flash renders directly via GPU instead of copying alpha buffers through CPU.
4. **Chromium GPU switches + `mms.cfg` (+ Windows DirectX GPU preference):**
   Enables GPU rasterization, zero-copy, accelerated 2D canvas, ignores GPU blocklist, disables background timer throttling, sets `--max-old-space-size=4096`, writes `OverrideGPUValidation=1` to `mms.cfg`, and (on Windows) sets High Performance GPU preference in the DirectX registry key. Forces `device-scale-factor=1` by default (disable with `--keep-dpi`).

### Usage

1. Download the binary for your OS from [Releases](https://github.com/q0wqex/tgc-turbo-patch/releases).
2. Close **Tortuga Game Club**.
3. Run:

```bash
tgc-turbo-patch
```

An unmodified backup is always saved to `app.asar.bak`.

### Options

| Flag | Description |
|---|---|
| `--asar <PATH>` | Custom path to `app.asar` |
| `--keep-dpi` | Do not force `device-scale-factor=1` (useful on 4K / Retina displays) |
| `--keep-wmode` | Keep `wmode:"transparent"` instead of `wmode:"direct"` |
| `--restore` | Restore original `app.asar` from `app.asar.bak` and revert tweaks |
| `--clear-cache` | Delete the `SwfFastCache` directory |

### Windows tip
On hybrid Intel CPUs (P + E cores), you can additionally pin `Tortuga Game Club.exe` to P-cores with `High` priority via **System Informer** or **Process Lasso**, and exclude the `SwfFastCache` and launcher install folders from Windows Defender.

### Build from source

```bash
cargo build --release
```

## License

MIT
