# tgc-turbo-patch

[Русский](#русский) | [English](#english)

---

## Русский

Кроссплатформенный патч производительности для **Tortuga Game Club** (Windows, macOS arm64/x86_64, Linux) на чистом Rust. Не изменяет ни один игровой `.swf` файл.

### Что нового в `v0.3.0`

- **Графический интерфейс**: запуск exe без аргументов открывает окно (патч, откат, очистка кэша, статус, ярлык, все флаги чекбоксами). Терминальный режим: любые флаги или `--cli`.
- **Автозакрытие Аватарии** перед патчем/откатом (`--close-tgc`, в GUI включено по умолчанию).
- **Кэш**: RAM-кэш мелких файлов (≤ 64 КБ), кэш `crossdomain.xml`, кэш аватарок ОК / Моего Мира по хэшу URL, защита от `MAX_PATH`, чистка старых MD5-версий бандлов.
- **Запуск**: прямой стриминг ответов без лишнего `PassThrough`, буферы чтения по размеру файла, `UV_THREADPOOL_SIZE=16`, `spellcheck: false`.
### Что нового и что исправляет `v0.2.1`

1. **Кэш-движок v2 (`SwfFastCache` + HTTP/2 + RAM-индекс):**
   - Кэширует `.swf`, `.abz`, `.zip` (включая главный `config_all_ru.zip` ~2 МБ!), `.jpg`, `.png`, `.webp`, `.gif`, `.mp3`, `.xml`, `.json` с основного CDN `cdn-sp.tortugasocial.com` **и** официального зеркала `cdn-s.tortuga.games` в общем пространстве имён.
   - Кэширует аватарки друзей из соцсетей (`*.userapi.com`, `*.vkuserphoto.ru`, `*.mycdn.me`) и мгновенно отвечает `404` на мёртвый `content.foto.my.mail.ru/crossdomain.xml`.
   - **3-уровневая стратегия валидации:**
     - **Immutable** (`_<md5>` и `_X.Y.Z`) — отдаётся с SSD мгновенно и навсегда.
     - **Входные конфиги без версии** (`appconfig*.xml`, `versions.json`, `pnz-island.swf`) — условная проверка `ETag` / `Last-Modified` (исправляет зависание старой версии Тропикании).
     - **Неверсионированная статика** (мебель, музыка, прелоадеры, контейнер) — **Stale-While-Revalidate (SWR)**: мгновенный ответ с SSD + тихая фоновая проверка раз в 24 часа.
   - **HTTP/2 мультиплексирование (`h2`)** с прозрачным fallback на HTTP/1.1 `keepAlive`, **RAM-индекс** (без `fs.statSync` на каждый файл), буфер чтения **512 КБ**, **дедупликация** параллельных загрузок, проброс всех заголовков и многочанковых `POST`-тел, авто-очистка старых версий движка и `*.tmp.*`.

2. **Реверс-тюнинг Adobe Pepper Flash 32 (`mms.cfg`) и Chromium 85:**
   - Вместо неработающих флагов старого патча используются реальные флаги **Chromium 85**: `ignore-gpu-blacklist`, `enable-gpu-rasterization`, `enable-oop-rasterization`, `enable-zero-copy`, `disable-features=CalculateNativeWinOcclusion`, `disable-breakpad`, `disable-logging`, `force-device-scale-factor=1` (можно отключить `--keep-dpi`).
   - Проверенные параметры парсера **`pepflashplayer.dll` 32.0.0.169** в `mms.cfg` (с резервной копией `mms.cfg.bak`):
     - `CacheSizeBindings=0` и `CacheSizeMetadata=0` (в `QCache::resize` ноль снимает лимит `0xFFFFFFFF`; заводские дефолты: `32` и `1`!),
     - `GCOption=-load=2.5,25,2.0,100,1.75,300,1.5`, `GCOption=-loadCeiling=1.25`, `GCOption=-gcwork=0.10` (мягче порог GC на больших кучах `> 300 МБ`),
     - `FullFramerateWhenInvisible=1` (не роняет тики сокета при Alt-Tab),
     - `ScriptStuckTimeout=60` (защита от `Error #1502` в тяжёлых комнатах),
     - `TimerJitterMicroseconds=0` / `EventJitterMicroseconds=0` (убирает задержку 100 мкс),
     - `AS3Hardening=0`, `AS3OSR=4`, `AssetCacheSize=0`, `AutoUpdateDisable=1`.
   - Аппаратный вывод Flash: `wmode:"transparent"` → `wmode:"direct"`.

3. **Оптимизация оболочки Electron / Angular и приватность:**
   - **Авто-повышение приоритета** `Pepper Plugin` (`High`) и `GPU` (`AboveNormal`) прямо из `main.js` — на Windows 11 Thread Director сам переводит Flash на быстрые P-ядра без стороннего софта и хардкода масок ядер.
   - **Авто-скрытие окна лаунчера** во время игры (останавливает анимацию баннеров `slick-carousel` в фоне), `backgroundThrottling: false` только для игрового окна, отключение FCM пуш-клиента в окне игры.
   - Отключение 6-минутного поллинга апдейтера и мёртвой телеметрии InfluxDB (`192.168.3.21:8086`), `keepAlive` + `O(N)` `Buffer.concat` в `HttpService.js`, мгновенный локальный профиль игрока и 2-минутный кэш списка друзей, тихие `TGC.log` и **маскирование живых токенов в `system.log`**.

4. **Улучшенный Rust-патчер:**
   - **Защита от даунгрейда** при автообновлении TGC (автоматически обновляет `app.asar.bak`, если `app.asar` чистый/обновился).
   - Проверка блокировки файла до работы, линейная **extent-coalescing** перепаковка с буфером 1 МБ, авто-пауза при двойном клике на Windows, авто-`codesign` на macOS.
   - Флаг **`--slim`**: безопасно вырезает неиспользуемые dev-пакеты из `node_modules` и устаревшие ES5-бандлы (`app.asar` уменьшается с **~217 МБ до ~50 МБ**, JSON-заголовок — в разы!).

### Использование

1. Скачайте готовый бинарник для вашей ОС из [Releases](https://github.com/q0wqex/tgc-turbo-patch/releases):
   - **Windows (x64):** `tgc-turbo-patch-windows-x86_64.exe`
   - **macOS (Apple Silicon — M1 / M2 / M3 / M4):** `tgc-turbo-patch-macos-aarch64`
   - **macOS (Intel):** `tgc-turbo-patch-macos-x86_64`
   - **Linux (x64):** `tgc-turbo-patch-linux-x86_64`
2. Закройте **Tortuga Game Club**.
3. Запустите:

```bash
tgc-turbo-patch --slim
```

*(или просто двойным кликом для стандартного патча).*

**На macOS** один раз перед запуском (в терминале, на примере Apple Silicon):

```bash
chmod +x tgc-turbo-patch-macos-aarch64
./tgc-turbo-patch-macos-aarch64 --slim
```

*(Если macOS заблокирует запуск карантином — предварительно выполните `xattr -d com.apple.quarantine tgc-turbo-patch-macos-aarch64`.)*

Оригинальный `app.asar` сохраняется рядом как `app.asar.bak` (и автоматически обновляется при выходе новых версий TGC).

### Флаги

| Флаг | Описание |
|---|---|
| `--asar <PATH>` | Указать свой путь к `app.asar` |
| `--slim` | Вырезать мёртвые dev-пакеты `node_modules` и ES5-бандлы из `app.asar` |
| `--keep-dpi` | Не форсировать `device-scale-factor=1` (полезно для 4K / Retina) |
| `--keep-wmode` | Оставить `wmode:"transparent"` вместо `wmode:"direct"` |
| `--keep-launcher` | Не скрывать окно лаунчера во время игры |
| `--keep-updater` | Оставить 6-минутную фоновую проверку обновлений |
| `--no-http2` | Использовать HTTP/1.1 keep-alive вместо HTTP/2 |
| `--no-auto-priority` | Отключить авто-повышение приоритета Flash и GPU |
| `--shortcut` | Создать ярлык прямого запуска Аватарии (`app=1`, без окна лаунчера) |
| `--status` | Показать статус патча, версию TGC и размер кэша |
| `--restore` | Восстановить оригинальный `app.asar`, `mms.cfg` и откатить твики |
| `--clear-cache` | Удалить папку кэша `SwfFastCache` |

### Сборка из исходников

```bash
cargo build --release
```

---

## English

Cross-platform performance patch for **Tortuga Game Club** (Windows, macOS arm64/x86_64, Linux) written in pure Rust. Does not modify any game `.swf` files.

### What's new in `v0.3.0`

- **GUI**: running the exe without arguments opens a window (patch, restore, clear cache, status, shortcut, all flags as checkboxes). Terminal mode: pass any flag or `--cli`.
- **Auto-close the game** before patch/restore (`--close-tgc`, on by default in the GUI).
- **Cache**: RAM cache for small files (≤ 64 KB), `crossdomain.xml` caching, OK / My Mail avatar caching by URL hash, `MAX_PATH` protection, cleanup of old MD5 bundle versions.
- **Runtime**: direct response streaming (no extra `PassThrough`), size-aware read buffers, `UV_THREADPOOL_SIZE=16`, `spellcheck: false`.
### What's new in `v0.2.1`

1. **Cache Engine v2 (`SwfFastCache` + HTTP/2 + RAM index):**
   - Caches `.swf`, `.abz`, `.zip` (including the ~2 MB `config_all_ru.zip`!), `.jpg`, `.png`, `.webp`, `.gif`, `.mp3`, `.xml`, `.json` across both `cdn-sp.tortugasocial.com` and official mirror `cdn-s.tortuga.games`.
   - Caches social avatar thumbnails (`*.userapi.com`, `*.vkuserphoto.ru`, `*.mycdn.me`) and fast-fails dead `content.foto.my.mail.ru/crossdomain.xml` with `404` in `0 ms`.
   - **3-tier validation:**
     - **Immutable** (`_<md5>` / `_X.Y.Z`) — served instantly from SSD forever.
     - **Unversioned entry configs** (`appconfig*.xml`, `versions.json`, `pnz-island.swf`) — conditional `ETag` / `Last-Modified` validation (prevents stale Tropicania updates).
     - **Unversioned static assets** (furniture, music, preloaders, container) — **Stale-While-Revalidate (SWR)**: instant SSD hit + quiet background check every 24h.
   - **HTTP/2 multiplexing (`h2`)** with transparent HTTP/1.1 `keepAlive` fallback, **in-memory index** (no per-request `fs.statSync`), **512 KB** read buffer, **in-flight deduplication**, full header & multi-chunk `POST` forwarding, and automatic cleanup of old engine builds & `*.tmp.*`.

2. **Verified Adobe Pepper Flash 32 (`mms.cfg`) & Chromium 85 tuning:**
   - Uses exact **Chromium 85** switches: `ignore-gpu-blacklist`, `enable-gpu-rasterization`, `enable-oop-rasterization`, `enable-zero-copy`, `disable-features=CalculateNativeWinOcclusion`, `disable-breakpad`, `disable-logging`, `force-device-scale-factor=1` (disable with `--keep-dpi`).
   - Verified **`pepflashplayer.dll` 32.0.0.169** settings in `mms.cfg` (backs up existing file to `mms.cfg.bak`):
     - `CacheSizeBindings=0` & `CacheSizeMetadata=0` (`0` = unlimited `0xFFFFFFFF` in `QCache::resize`; factory defaults: `32` & `1`!),
     - `GCOption=-load=2.5,25,2.0,100,1.75,300,1.5`, `GCOption=-loadCeiling=1.25`, `GCOption=-gcwork=0.10` (relaxes MMgc threshold on large heaps `> 300 MB`),
     - `FullFramerateWhenInvisible=1`, `ScriptStuckTimeout=60`, `TimerJitterMicroseconds=0`, `EventJitterMicroseconds=0`, `AS3Hardening=0`, `AS3OSR=4`, `AssetCacheSize=0`, `AutoUpdateDisable=1`.
   - Hardware Flash output: `wmode:"transparent"` → `wmode:"direct"`.

3. **Electron / Angular shell optimization & privacy:**
   - **Automatic process priority boost** (`Pepper Plugin` → `High`, `GPU` → `AboveNormal`) directly from `main.js` — no external tools or hardcoded CPU masks required.
   - **Auto-hides launcher window** while playing (stops background `slick-carousel` redraws), sets `backgroundThrottling: false` only on game windows, skips redundant FCM push receiver in game windows.
   - Disables 6-minute auto-updater polling and dead internal InfluxDB telemetry (`192.168.3.21:8086`), adds `keepAlive` + `O(N)` `Buffer.concat` to `HttpService.js`, caches self/friend social profiles, silences verbose `TGC.log` IPC spam, and **redacts live tokens in `system.log`**.

4. **Improved Rust patcher:**
   - **Anti-downgrade backup refresh** when TGC auto-updates, pre-flight lock check, extent-coalescing **1 MB** ASAR repacker, Windows double-click auto-pause, and macOS ad-hoc `codesign`.
   - **`--slim` flag**: safely prunes unused dev `node_modules` packages and legacy ES5 bundles (shrinking `app.asar` from **~217 MB to ~50 MB**).

### Usage

1. Download the binary for your OS from [Releases](https://github.com/q0wqex/tgc-turbo-patch/releases):
   - **Windows (x64):** `tgc-turbo-patch-windows-x86_64.exe`
   - **macOS (Apple Silicon — M1 / M2 / M3 / M4):** `tgc-turbo-patch-macos-aarch64`
   - **macOS (Intel):** `tgc-turbo-patch-macos-x86_64`
   - **Linux (x64):** `tgc-turbo-patch-linux-x86_64`
2. Close **Tortuga Game Club**.
3. Run:

```bash
tgc-turbo-patch --slim
```

*(or double-click for the standard patch).*

**On macOS**, run once from Terminal (example for Apple Silicon):

```bash
chmod +x tgc-turbo-patch-macos-aarch64
./tgc-turbo-patch-macos-aarch64 --slim
```

*(If Gatekeeper blocks the binary, run `xattr -d com.apple.quarantine tgc-turbo-patch-macos-aarch64` first.)*

An unmodified backup is saved to `app.asar.bak` and automatically refreshed when Tortuga Game Club updates.

### Options

| Flag | Description |
|---|---|
| `--asar <PATH>` | Custom path to `app.asar` |
| `--slim` | Prune unused dev `node_modules` & ES5 bundles from `app.asar` |
| `--keep-dpi` | Do not force `device-scale-factor=1` (useful on 4K / Retina displays) |
| `--keep-wmode` | Keep `wmode:"transparent"` instead of `wmode:"direct"` |
| `--keep-launcher` | Keep launcher window visible during gameplay |
| `--keep-updater` | Keep 6-minute background update polling |
| `--no-http2` | Use HTTP/1.1 keep-alive instead of HTTP/2 |
| `--no-auto-priority` | Disable automatic Flash/GPU priority boost |
| `--shortcut` | Create direct Avataria launch shortcut (`app=1`, skips launcher) |
| `--status` | Show patch state, TGC version, and cache stats |
| `--restore` | Restore original `app.asar`, `mms.cfg`, and revert tweaks |
| `--clear-cache` | Delete the `SwfFastCache` directory |

### Build from source

```bash
cargo build --release
```

## License

MIT
