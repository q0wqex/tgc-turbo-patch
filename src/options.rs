use std::collections::BTreeSet;

pub const ALL_NOTIF_CATS: &[&str] = &[
    "login",
    "request_sent",
    "invite_result",
    "friend_help",
    "gifts",
    "shop",
    "fortune_jackpot",
    "events_created",
    "vip",
    "clan",
    "social_status",
    "mail_gifts",
    "activities",
    "fun_pranks",
    "pets",
    "rent",
    "craft",
    "fireworks",
    "events_info",
    "moderation",
    "snowballs",
    "rate_limit",
    "misc",
];

pub const INFO_ONLY_NOTIF_CATS: &[&str] = &[
    "login",
    "request_sent",
    "invite_result",
    "friend_help",
    "gifts",
    "shop",
    "pets",
    "rent",
    "craft",
    "fireworks",
    "events_info",
    "misc",
];

/// Full patch configuration shared across CLI, pipeline, patcher, and TUI.
#[derive(Clone, Debug)]
pub struct PatchOptions {
    pub slim: bool,
    pub close_tgc: bool,
    pub keep_dpi: bool,
    pub keep_launcher: bool,
    pub keep_updater: bool,
    pub no_http2: bool,
    pub no_auto_priority: bool,
    pub no_gc_tuning: bool,
    pub vk_friends_token: bool,
    pub no_lite_drones: bool,
    pub no_fix_swf_timers: bool,
    pub mute_notifs: BTreeSet<String>,
    pub editable_transfer: bool,
    pub bridge: bool,
    pub dev_strip_layer_blend: bool,
    pub dev_wmode_opaque: bool,
    pub dev_skip: Vec<String>,
    pub dev_mms_drop: Vec<String>,
    pub dev_mms_set: Vec<String>,
}

impl Default for PatchOptions {
    fn default() -> Self {
        Self {
            slim: true,
            close_tgc: true,
            keep_dpi: false,
            keep_launcher: false,
            keep_updater: false,
            no_http2: false,
            no_auto_priority: false,
            no_gc_tuning: false,
            vk_friends_token: true,
            no_lite_drones: false,
            no_fix_swf_timers: false,
            mute_notifs: BTreeSet::new(),
            editable_transfer: false,
            bridge: false,
            dev_strip_layer_blend: false,
            dev_wmode_opaque: false,
            dev_skip: Vec::new(),
            dev_mms_drop: Vec::new(),
            dev_mms_set: Vec::new(),
        }
    }
}

impl PatchOptions {
    pub fn dev_skip(&self, id: &str) -> bool {
        self.dev_skip.iter().any(|x| x == id)
    }

    pub fn disabled_recommended(&self) -> Vec<&'static str> {
        let mut disabled = Vec::new();
        if !self.slim {
            disabled.push("slim");
        }
        if !self.close_tgc {
            disabled.push("close-tgc");
        }
        if self.no_http2 {
            disabled.push("http2");
        }
        if self.no_gc_tuning {
            disabled.push("gc-tuning");
        }
        if self.no_auto_priority && !cfg!(target_os = "macos") {
            disabled.push("auto-priority");
        }
        if self.keep_launcher {
            disabled.push("hide-launcher");
        }
        if self.keep_updater {
            disabled.push("quiet-updater");
        }
        if self.keep_dpi && !cfg!(target_os = "macos") {
            disabled.push("dpi");
        }
        if !self.vk_friends_token {
            disabled.push("vk-friends-token");
        }
        if self.no_lite_drones {
            disabled.push("lite-drones");
        }
        if self.no_fix_swf_timers {
            disabled.push("fix-swf-timers");
        }
        disabled
    }

    pub fn extra_summary(&self) -> Vec<String> {
        let mut extras = Vec::new();
        if !self.mute_notifs.is_empty() {
            let list: Vec<&str> = self.mute_notifs.iter().map(|s| s.as_str()).collect();
            extras.push(format!("mute-notifs={}", list.join(",")));
        }
        if self.editable_transfer {
            extras.push("editable-transfer".to_string());
        }
        if self.bridge {
            extras.push("bridge".to_string());
        }
        extras
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Main,
    Perf,
    Misc,
    Notifs,
    System,
    Dev,
}

pub const ALL_TABS: [Tab; 6] = [
    Tab::Main,
    Tab::Perf,
    Tab::Misc,
    Tab::Notifs,
    Tab::System,
    Tab::Dev,
];

impl Tab {
    pub fn index(self) -> usize {
        match self {
            Tab::Main => 0,
            Tab::Perf => 1,
            Tab::Misc => 2,
            Tab::Notifs => 3,
            Tab::System => 4,
            Tab::Dev => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Main => "Осн.",
            Tab::Perf => "Произв.",
            Tab::Misc => "Разное",
            Tab::Notifs => "Увед.",
            Tab::System => "Сист.",
            Tab::Dev => "Dev",
        }
    }
}

pub struct OptSpec {
    pub tab: Tab,
    pub title: &'static str,
    pub desc: &'static str,
    pub default_on: bool,
    pub recommended: bool,
    pub windows_only: bool,
    /// CLI flag emitted when turned OFF (for `default_on: true`).
    pub flag_when_off: &'static str,
    /// CLI flag emitted when turned ON (for `default_on: false` non-notif options).
    pub flag_when_on: &'static str,
    /// Notification category id when `tab == Tab::Notifs` (bundled into `--mute-notifs=...`).
    pub notif_cat: &'static str,
}

impl OptSpec {
    pub const fn is_supported(&self) -> bool {
        !(self.windows_only && cfg!(target_os = "macos"))
    }
}

pub const OPTS: [OptSpec; 67] = [
    // --- Tab 1: Основное (patcher-level) ---
    OptSpec {
        tab: Tab::Main,
        title: "Облегчить клиент (Slim)",
        desc: "Вырезает лишние dev-пакеты и старые скрипты из app.asar (~207 → ~38 МБ). Ускоряет запуск игры.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-slim",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Main,
        title: "Фикс друзей VK",
        desc: "Чинит загрузку друзей и соседей из VK: один раз запросит доп. вход, основной вход не трогает.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-vk-friends-token",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Main,
        title: "Масштаб 1:1 (высокий DPI)",
        desc: "Повышает FPS при масштабе Windows 125–200%. Отключите, если интерфейс на 4K кажется мелким.",
        default_on: true,
        recommended: true,
        windows_only: true,
        flag_when_off: "--no-dpi",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Main,
        title: "Без фоновых проверок (6 мин)",
        desc: "Отключает опрос обновлений каждые 6 минут. Проверка при запуске остаётся — обновления приходят.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-quiet-updater",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Main,
        title: "Закрывать игру перед патчем",
        desc: "Если Tortuga Game Club запущен, патчер сам аккуратно закроет его, чтобы app.asar не был заблокирован.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-close-tgc",
        flag_when_on: "",
        notif_cat: "",
    },
    // --- Tab 2: Производительность ---
    OptSpec {
        tab: Tab::Perf,
        title: "Лёгкие дроны (VipDrone)",
        desc: "Упрощает VipDrone.swf (~4 → ~0.6 МБ): убирает blendMode=layer, замораживает циклы и включает cacheAsBitmap.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-lite-drones",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Perf,
        title: "Фикс утечек и памяти SWF",
        desc: "Чинит утечки setTimeout и форк-бомбы в SWF, чистит сцену /swf/ и ограничивает кэш скелетов (100 → 6).",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-fix-swf-timers",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Perf,
        title: "HTTP/2 для загрузки",
        desc: "Загружает ресурсы комнат и одежды по HTTP/2 в одном соединении (с автооткатом на HTTP/1.1).",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-http2",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Perf,
        title: "Приоритет Flash и GPU",
        desc: "Повышает приоритет процессов Flash (High) и GPU (AboveNormal). Удерживает игру на быстрых ядрах.",
        default_on: true,
        recommended: true,
        windows_only: true,
        flag_when_off: "--no-auto-priority",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Тюнинг GC Flash",
        desc: "GCOption в mms.cfg: -load, -loadCeiling, -gcwork. Выкл. — стандартный GC Flash.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--no-gc-tuning",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Безлимитные кеши AVM2",
        desc: "CacheSizeBindings=0 и CacheSizeMetadata=0: кеши метаданных классов без лимита. Выкл. — дефолты Flash (32 и 1).",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=CacheSizeBindings,CacheSizeMetadata",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Встроенный AssetCache Flash выключен",
        desc: "AssetCacheSize=0: отключает AssetCache Flash (кеш SWF делает наш SwfFastCache). Выкл. — кеш Flash включён.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=AssetCacheSize",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Ранний JIT OSR",
        desc: "AS3OSR=4: on-stack-replacement включается раньше на горячих циклах интерфейса.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=AS3OSR",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "JIT без hardening",
        desc: "AS3Hardening=0: убирает constant-blinding в JIT (быстрее). Выкл. — защита включена.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=AS3Hardening",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Полный FPS в фоне",
        desc: "FullFramerateWhenInvisible=1: ENTER_FRAME и сокеты живут при Alt-Tab/сворачивании. Выкл. — Flash тормозит в фоне.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=FullFramerateWhenInvisible",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Таймаут скрипта 60 с",
        desc: "ScriptStuckTimeout=60: нет ошибки #1502 на тяжёлых комнатах. Выкл. — 15 с по умолчанию.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=ScriptStuckTimeout",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Без jitter таймеров и событий",
        desc: "TimerJitter/EventJitter=0: убирает 100 мкс джиттера (защита от Spectre). Выкл. — джиттер включён.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=TimerJitterMicroseconds,EventJitterMicroseconds",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Автообновление Flash выключено",
        desc: "AutoUpdateDisable=1: Flash не проверяет обновления. Выкл. — проверка включена.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-mms-drop=AutoUpdateDisable",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Файл mms.cfg (настройки Flash)",
        desc: "Патч пишет mms.cfg. Выкл. — файл не трогается совсем, все mms-пункты выше не действуют.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=mms",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "GPU высокой производительности (Windows)",
        desc: "Ставит в реестре предпочтение дискретной видеокарты для игры.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=gpu-pref",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Флаги GPU/Chromium в main.js",
        desc: "Весь блок Chromium-флагов (breakpad, logging, GPU-растеризация, zero-copy, occlusion, масштаб 1:1). Выкл. — блок не добавляется.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=gpu-switches",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Без краш-репортов и логов Chromium",
        desc: "disable-breakpad и disable-logging: меньше диска и CPU.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=breakpad-logging",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "GPU-растеризация и zero-copy",
        desc: "ignore-gpu-blacklist, gpu-rasterization, oop-rasterization, zero-copy.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=gpu-raster",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Отключён occlusion окна",
        desc: "CalculateNativeWinOcclusion выключен: Windows не считает окно закрытым и не сбрасывает кадры.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=gpu-occlusion",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Кеш-движок v2 (SSD)",
        desc: "Подмена reimplementProtocols(): кеш SWF/ZIP/аватаров на диске, HTTP/2, приоритет, дроны, фикс таймеров, VK-токен. Выкл. — всё это не работает.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=cache-v2",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Патч IPC: окно игры и лаунчер",
        desc: "Окно игры без throttling, скрытие лаунчера, глушение FCM и логов IPC.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=ipc",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Патч updateHandler",
        desc: "Отключает опрос обновлений раз в 6 минут.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=updater-js",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Патч BigBrother",
        desc: "Отключает мёртвую телеметрию на 192.168.3.21.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=bigbrother",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Патч HttpService",
        desc: "Buffer.concat за O(N) и обработка ошибок ответа.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=http-service",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Патч Logger",
        desc: "Скрывает живые токены в system.log.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=logger",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Правка index.html",
        desc: "Вырезает nomodule/ES5-скрипты из dist/index.html.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=index-html",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Заглушен TGC.log",
        desc: "Flash не пишет console.log в рендерер на каждый вызов TGC.log().",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=renderer-log",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Локальный профиль игрока",
        desc: "Свой профиль берётся локально без VK users.get при старте.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=renderer-selfprofile",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Кеш списка друзей (2 мин)",
        desc: "Список друзей кешируется на 2 минуты.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=renderer-friends",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Дисковый кэш патченных SWF",
        desc: "Сохраняет пропатченные pnz-city, VipDrone и тяжёлые SWF в SwfFastCache/_patched/ для мгновенного старта (~20 мс вместо ~3 с).",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=swf-disk-cache",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Лимит кэша мебели и иконок (45/40)",
        desc: "Ограничивает кэш SWF мебели (100 → 45) и иконок домов (150 → 40) в pnz-city.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=abc-mem-caches",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "GC при смене комнаты (World)",
        desc: "Вызывает System.pauseForGCIfCollectionImminent(0.25) в World.destroy() при выходе из локации.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=abc-world-gc",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Лимит лага World (анти-#1502)",
        desc: "Ограничивает накопленный maxLagTime значением frameTime*5 в World.play(), убирая зависание #1502.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=abc-world-lag",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Отключить рябь воды (perlinNoise)",
        desc: "Отключает покадровый perlinNoise + DisplacementMapFilter в pnz-city без снижения общего качества графики.",
        default_on: true,
        recommended: false,
        windows_only: false,
        flag_when_off: "--dev-skip=abc-no-water-ripple",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Убрать blendMode=layer в SWF (эксп.)",
        desc: "Заменяет PlaceObject3 с blendMode=layer на PlaceObject2 в /swf/ (сохраняя add/multiply/screen). Снижает CPU/RAM на одежде.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "--dev-strip-layer-blend",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Dev,
        title: "Режим Flash wmode=opaque (эксп.)",
        desc: "Меняет wmode=transparent на opaque (убирает альфа-блендинг холста 25 FPS). Проверяйте RAM gpu-process.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "--dev-wmode-opaque",
        notif_cat: "",
    },
    // --- Tab 3: Разное ---
    OptSpec {
        tab: Tab::Misc,
        title: "Скрывать лаунчер в игре",
        desc: "Прячет окно лаунчера во время игры, убирая анимацию баннеров и лишнюю нагрузку. При выходе вернётся.",
        default_on: true,
        recommended: true,
        windows_only: false,
        flag_when_off: "--no-hide-launcher",
        flag_when_on: "",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Misc,
        title: "Ввод цифр при передаче",
        desc: "Делает поле количества при передаче ресурсов редактируемым: можно печатать число с клавиатуры.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "--editable-transfer",
        notif_cat: "",
    },
    OptSpec {
        tab: Tab::Misc,
        title: "Мост для внешних тулз (Bridge)",
        desc: "Включает локальный мост для tgc-clicker и других тулз через tgc-bridge.json. Без запущенной тулзы спит (0 мс).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "--bridge",
        notif_cat: "",
    },
    // --- Tab 4: Уведомления (22 категории, по умолчанию все показываются) ---
    OptSpec {
        tab: Tab::Notifs,
        title: "Вход друзей",
        desc: "Скрывает уведомления, когда друг заходит в игру.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "login",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Запрос отправлен",
        desc: "Скрывает «получит твой запрос через мгновение» (обмен, поцелуй, объятия, клан, игры…).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "request_sent",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Ответы на приглашения",
        desc: "Скрывает уведомления о принятии или отклонении приглашения.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "invite_result",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Помощь другу (запрос)",
        desc: "Скрывает подтверждение после отправки запроса помощи другу.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "friend_help",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Подарки (отпр. / забрать)",
        desc: "Скрывает уведомления «подарок отправлен» и «забери подарок».",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "gifts",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Покупки в магазине",
        desc: "Скрывает уведомления после покупки товаров и спецпредложений.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "shop",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Колесо фортуны (джекпот)",
        desc: "Скрывает уведомления о том, что кто-то выиграл джекпот (с кнопкой игры).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "fortune_jackpot",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Создание событий (город/клан)",
        desc: "Скрывает уведомления о новых событиях в городе и клане (с кнопкой перехода).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "events_created",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "VIP и дроны",
        desc: "Скрывает уведомления о покупке/подарке VIP, новом уровне VIP и новом дроне (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "vip",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Клан (заявки / уведомления)",
        desc: "Скрывает клановые уведомления и всплывающие панели клана (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "clan",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Отношения, достижения, рейтинги",
        desc: "Скрывает уведомления о новых отношениях, достижениях, репутации и топах (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "social_status",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Входящие подарки, письма, переводы",
        desc: "Скрывает входящие подарки, открытки, бутылки, письма, запросы и переводы предметов (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "mail_gifts",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Работы, локации, мини-игры",
        desc: "Скрывает приглашения на работу, каток, горнолыжку, мини-игры, кафе и 3D-принтер (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "activities",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Розыгрыши, торты, краски, чары",
        desc: "Скрывает уведомления о тортах, красках, мороженом, розыгрышах и чарах (с кнопками).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "fun_pranks",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Снежки (с ответом)",
        desc: "Скрывает уведомления «в тебя попали снежком» с кнопкой ответа.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "snowballs",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Питомцы",
        desc: "Скрывает уведомления о новом, удалённом, путешествующем питомце и просьбах помощи.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "pets",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Аренда (каток, сноуборд)",
        desc: "Скрывает уведомления об аренде инвентаря на катке, хоккее и сноуборде.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "rent",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Мастерская",
        desc: "Скрывает баннеры «готово / собрать» и «просьба отправлена» (мастерская работает).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "craft",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Салюты",
        desc: "Скрывает уведомления о взрывах фейерверков и массовых запусках.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "fireworks",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Сезонные ивенты",
        desc: "Скрывает сезонные карточки ивентов (покупки, награды, секреты, угощения, панели).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "events_info",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Жалобы, тикеты и модерация",
        desc: "Скрывает подтверждения жалоб, тикетов, почты и действий модератора (бан/разбан).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "moderation",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Лимит запросов («Слишком часто»)",
        desc: "Скрывает всплывающее окно ошибки «Вы слишком часто отправляете…» (серверный лимит не меняет).",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "rate_limit",
    },
    OptSpec {
        tab: Tab::Notifs,
        title: "Прочее (реклама, трофеи)",
        desc: "Скрывает рекламу мобильного, внешность, чат-декор, ДР/бутылку, отмену свадьбы и трофеи FD.",
        default_on: false,
        recommended: false,
        windows_only: false,
        flag_when_off: "",
        flag_when_on: "",
        notif_cat: "misc",
    },
];

/// Rebuilds the toggle state from the CLI options recorded in a patched client.
pub fn enabled_from_args(args: &[String]) -> [bool; OPTS.len()] {
    let muted: Vec<&str> = args
        .iter()
        .filter_map(|a| a.strip_prefix("--mute-notifs="))
        .flat_map(|s| s.split(','))
        .collect();
    let mut en = [false; OPTS.len()];
    for (i, o) in OPTS.iter().enumerate() {
        if !o.is_supported() {
            continue;
        }
        en[i] = if !o.notif_cat.is_empty() {
            muted.contains(&o.notif_cat)
        } else if !o.flag_when_off.is_empty() && args.iter().any(|a| a == o.flag_when_off) {
            false
        } else if !o.flag_when_on.is_empty() && args.iter().any(|a| a == o.flag_when_on) {
            true
        } else {
            o.default_on
        };
    }
    en
}

/// Converts TUI toggle state into CLI arguments for `--cli` execution.
pub fn args_from_enabled(enabled: &[bool; OPTS.len()], asar: &str) -> Vec<String> {
    let mut args = vec!["--cli".to_string()];
    for (i, spec) in OPTS.iter().enumerate() {
        if !spec.is_supported() || !spec.notif_cat.is_empty() {
            continue;
        }
        if !enabled[i] && !spec.flag_when_off.is_empty() {
            args.push(spec.flag_when_off.to_string());
        } else if enabled[i] && !spec.flag_when_on.is_empty() {
            args.push(spec.flag_when_on.to_string());
        }
    }
    let cats: Vec<&'static str> = OPTS
        .iter()
        .enumerate()
        .filter(|(i, o)| !o.notif_cat.is_empty() && o.is_supported() && enabled[*i])
        .map(|(_, o)| o.notif_cat)
        .collect();
    if !cats.is_empty() {
        args.push(format!("--mute-notifs={}", cats.join(",")));
    }
    let asar = asar.trim();
    if !asar.is_empty() {
        args.push("--asar".to_string());
        args.push(asar.to_string());
    }
    args
}

pub fn tab_opt_indices(tab: Tab) -> Vec<usize> {
    OPTS.iter()
        .enumerate()
        .filter(|(_, o)| o.tab == tab)
        .map(|(i, _)| i)
        .collect()
}

pub fn tab_counts(enabled: &[bool; OPTS.len()], tab: Tab) -> (usize, usize) {
    let mut on = 0usize;
    let mut total = 0usize;
    for (i, o) in OPTS.iter().enumerate() {
        if o.tab == tab && o.is_supported() {
            total += 1;
            if enabled[i] {
                on += 1;
            }
        }
    }
    (on, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_options_default_matches_recommended() {
        let opts = PatchOptions::default();
        assert!(opts.slim);
        assert!(opts.close_tgc);
        assert!(opts.vk_friends_token);
        assert!(!opts.no_http2);
        assert!(!opts.no_lite_drones);
        assert!(!opts.no_fix_swf_timers);
        assert!(!opts.editable_transfer);
        assert!(!opts.bridge);
        assert!(opts.mute_notifs.is_empty());
        assert!(opts.disabled_recommended().is_empty());
        assert!(opts.extra_summary().is_empty());
    }

    #[test]
    fn dev_skip_checks_configured_ids() {
        let mut opts = PatchOptions::default();
        assert!(!opts.dev_skip("ipc"));
        opts.dev_skip.push("ipc".to_string());
        opts.dev_skip.push("gpu-raster".to_string());
        assert!(opts.dev_skip("ipc"));
        assert!(opts.dev_skip("gpu-raster"));
        assert!(!opts.dev_skip("mms"));
    }

    #[test]
    fn enabled_args_roundtrip() {
        let mut en = [false; OPTS.len()];
        for (i, o) in OPTS.iter().enumerate() {
            en[i] = o.default_on && o.is_supported();
        }
        let et_idx = OPTS.iter().position(|o| o.flag_when_on == "--editable-transfer").unwrap();
        let br_idx = OPTS.iter().position(|o| o.flag_when_on == "--bridge").unwrap();
        let slim_idx = OPTS.iter().position(|o| o.flag_when_off == "--no-slim").unwrap();
        let jp_idx = OPTS.iter().position(|o| o.notif_cat == "fortune_jackpot").unwrap();
        en[et_idx] = true;
        en[br_idx] = true;
        en[slim_idx] = false;
        en[jp_idx] = true;

        let args = args_from_enabled(&en, "");
        assert_eq!(
            args,
            vec!["--cli", "--no-slim", "--editable-transfer", "--bridge", "--mute-notifs=fortune_jackpot"]
        );
        let back = enabled_from_args(&args);
        assert_eq!(back, en);

        let opts = PatchOptions {
            bridge: true,
            ..Default::default()
        };
        assert_eq!(opts.extra_summary(), vec!["bridge".to_string()]);

        // Roundtrip new Dev options
        let mut en2 = [false; OPTS.len()];
        for (i, o) in OPTS.iter().enumerate() {
            en2[i] = o.default_on && o.is_supported();
        }
        let sdc_idx = OPTS.iter().position(|o| o.flag_when_off == "--dev-skip=swf-disk-cache").unwrap();
        let slb_idx = OPTS.iter().position(|o| o.flag_when_on == "--dev-strip-layer-blend").unwrap();
        let wmo_idx = OPTS.iter().position(|o| o.flag_when_on == "--dev-wmode-opaque").unwrap();
        en2[sdc_idx] = false;
        en2[slb_idx] = true;
        en2[wmo_idx] = true;
        let args2 = args_from_enabled(&en2, "");
        assert!(args2.contains(&"--dev-skip=swf-disk-cache".to_string()));
        assert!(args2.contains(&"--dev-strip-layer-blend".to_string()));
        assert!(args2.contains(&"--dev-wmode-opaque".to_string()));
        assert_eq!(enabled_from_args(&args2), en2);
    }
}
