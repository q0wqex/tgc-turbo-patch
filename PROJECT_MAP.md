# Карта проекта `tgc-patch`

Архитектурный справочник для навигации и дальнейшей разработки (актуально после Варианта 3 рефакторинга).

## 1. Ограничения и цели сборки

- **0 внешних зависимостей**: пустой `[dependencies]` в [Cargo.toml](Cargo.toml), 0 npm/JS-пакетов. Используются только Rust `std` и встроенные API Node/Electron.
- **Профиль release**: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
- **Совместимость с Rust `1.77.2`**: CI собирает `i686-pc-windows-msvc` с `-C target-feature=+crt-static` на `1.77.2` (один бинарник для Windows 7–11, 32/64-bit). Перед сборкой на `1.77.2` в CI удаляется `Cargo.lock` (формат v4 требует 1.78+).
- **macOS**: универсальный бинарник (`aarch64-apple-darwin` + `x86_64-apple-darwin` через `lipo`).
- **Целевой JS-рантайм**: Electron `10.1.1` / Chromium `85.0.4183.93` / Node `12` / Adobe Pepper Flash `32.0.0.169` (ES2019).
- **Локальная оболочка**: Windows PowerShell 5.1 (без `&&` и `||`, использовать `;` и проверять `$LASTEXITCODE`).

---

## 2. Карта файлов и модулей

### Корень репозитория
| Файл | Назначение |
|---|---|
| [Cargo.toml](Cargo.toml) | Манифест пакета, версия (`0.5.3`), 0 зависимостей, профиль release |
| [build.rs](build.rs) | Склейка `src/js/runtime/*.js` в строгий IIFE, LZSS-сжатие с roundtrip-проверкой в `OUT_DIR`, встраивание manifest на Windows MSVC |
| [tgc-patch.exe.manifest](tgc-patch.exe.manifest) | UAC-манифест (`asInvoker` / `MANIFESTUAC:NO`) |
| [README.md](README.md) | Пользовательская и техническая документация |
| [.github/workflows/release.yml](.github/workflows/release.yml) | Сборка релизных бинарников, GitHub Release, orphan-ветка `cdn` + `latest.json` + purge jsDelivr |

### Rust-исходники (`src/`)
| Файл | Роль и ключевые символы |
|---|---|
| [src/main.rs](src/main.rs) | Точка входа: чистка `.old`, выбор TUI или CLI, пауза при двойном клике |
| [src/cli.rs](src/cli.rs) | Парсинг аргументов (`parse_args`, `recorded_args`, `CliRequest`), справка (`print_help`), делегирование в `pipeline::*` и `updater::*` через `pipeline::stdout_log` |
| [src/options.rs](src/options.rs) | Единый источник правды для настроек: `PatchOptions`, `ALL_NOTIF_CATS`, `INFO_ONLY_NOTIF_CATS`, `Tab`, `ALL_TABS`, `OptSpec`, `OPTS` (67 пунктов), `enabled_from_args`, `args_from_enabled`, `tab_counts` |
| [src/pipeline/mod.rs](src/pipeline/mod.rs) | Оркестрация: `StatusReport`, `inspect_status`, `emit_status`, `resolve_asar_path`, `stdout_log`, `clear_cache`, `restore_backup`, `apply_patch` (фаза `Asar` → repack → фаза `System`) |
| [src/pipeline/steps.rs](src/pipeline/steps.rs) | Унифицированный дескриптор этапов: `StepPhase`, `StepOutcome`, `StepReport`, `PatchContext`, `PatchStep`, `run_phase`, `ALL_STEPS` (13 этапов) |
| [src/patcher/mod.rs](src/patcher/mod.rs) | Фасад патчера, маркеры `PATCH_MARKER_PREFIX`, `ARGS_MARKER_START`, `args_marker`, `extract_applied_args`, `is_patched_main_js` |
| [src/patcher/assets.rs](src/patcher/assets.rs) | Встроенные LZSS-шаблоны (`REIMPLEMENT_PROTOCOLS_LZSS`, `BIG_BROTHER_LZSS`, `HTTP_SERVICE_LZSS`, `LOGGER_LZSS`), `decompress_lzss`, `patch_update_handler`, `patch_big_brother`, `patch_http_service`, `patch_logger` |
| [src/patcher/main_js.rs](src/patcher/main_js.rs) | Патч `main.js`: GPU/Chromium-флаги (`filter_gpu_snippet`), подмена `reimplementProtocols()`, вызов `turboSchedulePriorityBoost()` |
| [src/patcher/ipc.rs](src/patcher/ipc.rs) | `patch_ipc_controller`: `backgroundThrottling`, пропуск FCM в игровом окне, авто-скрытие лаунчера, тихие IPC-логи, `.catch` на `GET_REQUEST`/`POST_REQUEST`, вызов `global.__turboClearCache` |
| [src/patcher/renderer.rs](src/patcher/renderer.rs) | `patch_renderer_bundle` (заглушка `TGC.log`, локальный профиль, 2-минутный кэш друзей, VK dual-token), `patch_index_html_slim` |
| [src/asar.rs](src/asar.rs) | Чтение/запись ASAR-архивов: `AsarArchive`, `check_writable`, `find_files_matching`, `compute_slim_prune_list`, `repack_with_overrides_and_prune` |
| [src/json.rs](src/json.rs) | Собственный RFC 8259 JSON-парсер и сериализатор (`Value`, `from_slice`) |
| [src/platform.rs](src/platform.rs) | Платформенный слой (все функции с выводом принимают `log: &mut dyn FnMut(&str)`): поиск `app.asar`, `mms.cfg`, реестр GPU (Windows), `codesign` (macOS), ярлык запуска, `close_tgc` |
| [src/updater.rs](src/updater.rs) | Self-updater через системный `curl`: `check_for_update` (GitHub API → jsDelivr fallback), `perform_update(log)` с проверкой magic bytes и pure-Rust SHA-256 |

### TUI (`src/tui/`)
| Файл | Роль |
|---|---|
| [src/tui/mod.rs](src/tui/mod.rs) | Цикл событий, проверка обновлений в фоне, `Event`, `available`, `run`, unit-тесты рендера и `apply_status_report` |
| [src/tui/app.rs](src/tui/app.rs) | Состояние `App`, обработка клавиш/мыши, `spawn_worker` (прямой вызов `pipeline::*`, `platform::*`, `updater::*` в фоновом потоке), `Msg::Line` / `Msg::StatusDone` / `Msg::Done` (без self-subprocess и парсинга stdout) |
| [src/tui/render.rs](src/tui/render.rs) | Отрисовка шапки, вкладок, списка опций, вкладки «Сист.», лога и подсказок |
| [src/tui/canvas.rs](src/tui/canvas.rs) | Буфер ячеек терминала, diff-flush, `truncate_chars`, `wrap_chars` |
| [src/tui/theme.rs](src/tui/theme.rs) | Палитра RGB-цветов |
| [src/tui/term_win.rs](src/tui/term_win.rs) | Универсальный Win32 бэкенд (`WriteConsoleOutputW` + `ReadConsoleInputW`, 16 цветов, работает на Win7–11) |
| [src/tui/term_unix.rs](src/tui/term_unix.rs) | Unix/macOS бэкенд (`termios` + ANSI/256/truecolor + SGR mouse) |

### JS-рантайм и шаблоны (`src/js/`)
| Файл | Роль |
|---|---|
| [src/js/big_brother.js](src/js/big_brother.js) | Заглушка телеметрии `BigBrotherController` |
| [src/js/http_service.js](src/js/http_service.js) | `HttpService` с `O(N)` `Buffer.concat` и обработкой ошибок |
| [src/js/logger.js](src/js/logger.js) | `Logger` с маскированием живых токенов в `system.log` |
| [src/js/runtime/00_config.js](src/js/runtime/00_config.js) | Плейсхолдеры `__TURBO_*__`, RAM-кэш, статистика `turboStats` |
| [src/js/runtime/10_cache_index.js](src/js/runtime/10_cache_index.js) | Индекс `SwfFastCache`, `_patched/` дисковый кэш (LRU 300 МБ), `_meta.json`, авто-чистка старых версий, классификация URL, `turboClearCacheNow` |
| [src/js/runtime/20_priority.js](src/js/runtime/20_priority.js) | `turboSchedulePriorityBoost` (Windows: `Pepper Plugin` → High, `GPU` → AboveNormal) |
| [src/js/runtime/30_swf_common.js](src/js/runtime/30_swf_common.js) | Предикаты кандидатов SWF, асинхронный inflate, `turboEncodeSwfTag` |
| [src/js/runtime/30_abc_core.js](src/js/runtime/30_abc_core.js) | Общий ABC-движок: `turboReadU30`/`WriteU30`, `turboParseAbc`, `turboWalkAbcOps`, `turboCreateAbcEmitter`, `turboApplyAbcInPlacePatches` |
| [src/js/runtime/31_abc_timers.js](src/js/runtime/31_abc_timers.js) | Фикс утечек `setTimeout`/`setInterval`, форк-бомб, зачистка корневой сцены `/swf/*.swf` и опциональное удаление `blendMode=layer` |
| [src/js/runtime/32_abc_avatar.js](src/js/runtime/32_abc_avatar.js) | Патчи `pnz-city_*.swf`: лимиты скелетов (`100 → 6`), мебели (`100 → 45`), иконок (`150 → 40`), GC при `World.destroy()`, `maxLagTime` clamp и отключение ряби воды (`perlinNoise`) |
| [src/js/runtime/33_abc_notifs.js](src/js/runtime/33_abc_notifs.js) | Выборочное глушение 23 категорий уведомлений (в т.ч. `Multiname kind=9`) |
| [src/js/runtime/34_abc_transfer.js](src/js/runtime/34_abc_transfer.js) | Редактируемые числовые поля при передаче ресурсов |
| [src/js/runtime/35_swf_pipeline.js](src/js/runtime/35_swf_pipeline.js) | Связка SWF-патчей (`pnz-city`, `VipDrone.swf`) |
| [src/js/runtime/40_net_cache.js](src/js/runtime/40_net_cache.js) | HTTP/2 с fallback на HTTP/1.1, SWR-ревалидация, дедупликация, стриминг на диск |
| [src/js/runtime/45_bridge.js](src/js/runtime/45_bridge.js) | Опциональный мост (`--bridge`) для внешних тулз (`tgc-clicker`) через `tgc-bridge.json` |
| [src/js/runtime/50_protocol.js](src/js/runtime/50_protocol.js) | `reimplementProtocols()` — перехват `https` через `protocol.interceptStreamProtocol` |

### Тесты (`tests/`)
| Файл | Роль |
|---|---|
| [tests/abc_runtime_test.js](tests/abc_runtime_test.js) | Синтетические ABC-фикстуры (таймеры, скелеты, уведомления, transfer), `notifs_multiname_kind9_test`, `runtime_isolation_test` (проверка IIFE и экспортов) |
| [tests/abc_golden.json](tests/abc_golden.json) | Эталонные SHA-256 и патчи для ABC-тестов |

---

## 3. Этапы патча (`ALL_STEPS` в `src/pipeline/steps.rs`)

Порядок важен: `slim-prune` обязан идти до `renderer`.

| # | `id` (`--dev-skip`) | Фаза | `is_applicable` | Действие |
|---|---|---|---|---|
| 1 | `main-js` | `Asar` | всегда | Патч `main.js` + маркер `args_marker`. Внутри проверяются sub-skip: `gpu-switches`, `breakpad-logging`, `gpu-raster`, `gpu-occlusion`, `cache-v2` |
| 2 | `ipc` | `Asar` | всегда | `js/ipc/IpcController.js` |
| 3 | `updater-js` | `Asar` | `!opts.keep_updater` | `js/system/updateHandler.js` |
| 4 | `bigbrother` | `Asar` | всегда | `js/bigBrother/BigBrotherController.js` |
| 5 | `http-service` | `Asar` | всегда | `js/net/HttpService.js` |
| 6 | `logger` | `Asar` | всегда | `js/Logger.js` |
| 7 | `slim-prune` | `Asar` | `opts.slim` | Вычисление `ctx.pruned` (dev `node_modules` и ES5-бандлы) |
| 8 | `index-html` | `Asar` | `opts.slim` | Удаление ES5 `nomodule` скриптов из `dist/index.html` |
| 9 | `renderer` | `Asar` | всегда | Патч `dist/main-es*.js`. Внутри проверяются sub-skip: `renderer-log`, `renderer-selfprofile`, `renderer-friends` |
| 10 | `mms` | `System` | всегда | Обновление `mms.cfg` (после repack ASAR) |
| 11 | `gpu-pref` | `System` | `cfg!(target_os = "windows")` | Предпочтение дискретной GPU в реестре Windows |
| 12 | `macos-resign` | `System` | `cfg!(target_os = "macos")` | Ad-hoc `codesign` `.app` на macOS |
| 13 | `shortcut` | `System` | `ctx.make_shortcut` | Создание ярлыка прямого запуска (`app=1`) |

---

## 4. JS-рантайм и IIFE-изоляция

- [build.rs](build.rs) собирает `RUNTIME_PARTS` в детерминированном порядке:
  `00_config.js` → `10_cache_index.js` → `20_priority.js` → `30_swf_common.js` → `30_abc_core.js` → `31_abc_timers.js` → `32_abc_avatar.js` → `33_abc_notifs.js` → `34_abc_transfer.js` → `35_swf_pipeline.js` → `40_net_cache.js` → `50_protocol.js`.
- Всё обёрнуто в строгий IIFE:
  ```js
  /* TGC_TURBO_PATCH_PROTO */
  const { reimplementProtocols, turboSchedulePriorityBoost } = (function () {
  'use strict';
  ...
  global.__turboClearCache = turboClearCacheNow;
  return {
      reimplementProtocols: reimplementProtocols,
      turboSchedulePriorityBoost: turboSchedulePriorityBoost
  };
  })();
  ```
- **Экспортируются наружу только**: `reimplementProtocols`, `turboSchedulePriorityBoost`, `global.__turboClearCache`. Внутренние хелперы не утекают в область видимости `main.js`.
- **Инварианты для `pipeline::inspect_status` и тестов**: не переименовывать строки `TURBO_USE_HTTP2 = __TURBO_USE_HTTP2__`, `TURBO_AUTO_PRIO = __TURBO_AUTO_PRIO__`, `TURBO_LITE_DRONES = __TURBO_LITE_DRONES__`, `TURBO_FIX_SWF_TIMERS = __TURBO_FIX_SWF_TIMERS__`, `TURBO_MUTE_NOTIFS = new Set(__TURBO_MUTE_NOTIFS__)`, `TURBO_EDITABLE_TRANSFER = __TURBO_EDITABLE_TRANSFER__`, `TURBO_BRIDGE = __TURBO_BRIDGE__`, `function reimplementProtocols()`.

---

## 5. Потоки данных

```text
Сборка:
  src/js/runtime/*.js ──► build.rs (IIFE + LZSS) ──► OUT_DIR/*.lzss ──► src/patcher/assets.rs

Выполнение:
  CLI (src/cli.rs) ─────────────────────────┐
                                            ├──► pipeline::{apply_patch, restore_backup, clear_cache, inspect_status}
  TUI (src/tui/app.rs, background thread) ──┘       │
       ▲                                            ├──► StepPhase::Asar  (ALL_STEPS → overrides/pruned → repack)
       └── mpsc: Msg::Line / Msg::StatusDone ───────┴──► StepPhase::System (platform::*)
```

- CLI передаёт `&mut pipeline::stdout_log`.
- TUI передаёт closure-sink, отправляющий `Msg::Line(String)` в `mpsc::Sender<Msg>`, а для статуса получает структурированный `StatusReport` (`Msg::StatusDone`).

---

## 6. Чеклисты («Как добавить…»)

- **Новую опцию патча**:
  1. Добавить поле и логику в `PatchOptions` ([src/options.rs](src/options.rs)).
  2. Добавить запись `OptSpec` в `OPTS` (и обновить размер массива `[OptSpec; N]`).
  3. Добавить обработку флага в `cli::parse_args` и описание в `cli::print_help` ([src/cli.rs](src/cli.rs)).
  4. Подключить опцию в нужном `PatchStep` или `src/patcher/*.rs` и (если нужно) в `pipeline::inspect_status`.
- **Новый этап `PatchStep`**:
  1. Реализовать структуру и `impl PatchStep` в [src/pipeline/steps.rs](src/pipeline/steps.rs).
  2. Добавить `&MyStep` в `ALL_STEPS` на нужную позицию (с учётом фазы и зависимостей).
  3. Проверить уникальность `id` тестом `all_steps_have_unique_ids_and_valid_order`.
- **Новую категорию уведомлений**:
  1. Добавить id в `ALL_NOTIF_CATS` (и при необходимости в `INFO_ONLY_NOTIF_CATS`) в [src/options.rs](src/options.rs).
  2. Добавить `OptSpec` в `OPTS` (`tab: Tab::Notifs`, `notif_cat: "<id>"`).
  3. Добавить ключи/классы в [src/js/runtime/33_abc_notifs.js](src/js/runtime/33_abc_notifs.js).
- **Изменение JS-рантайма / ABC-патчей**:
  1. Сохранять совместимость с Node 12 (без `?.`, `??`, `replaceAll`).
  2. Прогнать `node tests\abc_runtime_test.js` (если эталон осознанно меняется — сверить через `--print-golden`).
  3. Если добавляется новый файл в `src/js/runtime/`, добавить его в `RUNTIME_PARTS` в [build.rs](build.rs).

---

## 7. Проверка и релиз

Локальная проверка (PowerShell 5.1):
```powershell
cargo test; if ($LASTEXITCODE -eq 0) { node tests\abc_runtime_test.js }; if ($LASTEXITCODE -eq 0) { cargo build --release }
```

Релизный процесс ([.github/workflows/release.yml](.github/workflows/release.yml)):
1. Поднять `version` в [Cargo.toml](Cargo.toml).
2. Закоммитить изменения и поставить тег `vX.Y.Z`, запушить ветку и тег.
3. GitHub Actions автоматически:
   - собирает `tgc-patch-windows.exe` (Rust `1.77.2`, `i686-pc-windows-msvc`, static CRT) и `tgc-patch-macos` (universal `arm64`+`x86_64`),
   - прикрепляет артефакты к GitHub Release `vX.Y.Z`,
   - публикует orphan-ветку `cdn` с `latest.json` (SHA-256) и сбрасывает кэш jsDelivr.
