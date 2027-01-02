const turboOs = require('os');
if (!process.env.UV_THREADPOOL_SIZE) {
    process.env.UV_THREADPOOL_SIZE = '16';
}
let turboHttp2 = null;
try {
    turboHttp2 = require('http2');
} catch (_) {}
let turboZlib = null;
try {
    turboZlib = require('zlib');
} catch (_) {}

const TURBO_USE_HTTP2 = __TURBO_USE_HTTP2__;
const TURBO_AUTO_PRIO = __TURBO_AUTO_PRIO__;
const TURBO_LITE_DRONES = __TURBO_LITE_DRONES__;
const TURBO_FIX_SWF_TIMERS = __TURBO_FIX_SWF_TIMERS__;
const TURBO_MUTE_NOTIFS = new Set(__TURBO_MUTE_NOTIFS__);
const TURBO_HIDE_INFO_NOTIFS = TURBO_MUTE_NOTIFS.size > 0;
const TURBO_EDITABLE_TRANSFER = __TURBO_EDITABLE_TRANSFER__;
const TURBO_AVATAR_CACHE_LIMIT = 6;
const TURBO_FURNITURE_CACHE_LIMIT = 45;
const TURBO_ICON_CACHE_LIMIT = 40;
const TURBO_SWF_SANITIZE_VER = 3;
const TURBO_VK_FRIENDS_TOKEN = __TURBO_VK_FRIENDS_TOKEN__;
const TURBO_BRIDGE = __TURBO_BRIDGE__;
const TURBO_SWF_DISK_CACHE = __TURBO_SWF_DISK_CACHE__;
const TURBO_ABC_MEM_CACHES = __TURBO_ABC_MEM_CACHES__;
const TURBO_ABC_WORLD_GC = __TURBO_ABC_WORLD_GC__;
const TURBO_ABC_WORLD_LAG = __TURBO_ABC_WORLD_LAG__;
const TURBO_ABC_NO_WATER_RIPPLE = __TURBO_ABC_NO_WATER_RIPPLE__;
const TURBO_STRIP_LAYER_BLEND = __TURBO_STRIP_LAYER_BLEND__;
const TURBO_WMODE_OPAQUE = __TURBO_WMODE_OPAQUE__;
const TURBO_PATCHED_DISK_MIN_ORIG = 256 * 1024;
const TURBO_PATCHED_DISK_MAX_TOTAL = 300 * 1024 * 1024;
const turboLiteDroneCache = new Map();
const TURBO_TIMER_FIX_CACHE_MAX_FILE = 4 * 1024 * 1024;
const TURBO_TIMER_FIX_CACHE_MAX_TOTAL = 16 * 1024 * 1024;
const turboTimerFixCache = new Map();
let turboTimerFixCacheBytes = 0;

function turboTimerFixCacheDrop(file) {
    const c = turboTimerFixCache.get(file);
    if (c) {
        turboTimerFixCacheBytes -= c.buf.length;
        turboTimerFixCache.delete(file);
    }
}

function turboTimerFixCachePut(file, origSize, buf, metaInfo) {
    if (!buf || buf.length > TURBO_TIMER_FIX_CACHE_MAX_FILE) return;
    turboTimerFixCacheDrop(file);
    turboTimerFixCache.set(file, {
        origSize: origSize,
        buf: buf,
        hasTimers: !!(metaInfo && metaInfo.hasTimers),
        rootPlaces: (metaInfo && metaInfo.rootPlaces) || 0
    });
    turboTimerFixCacheBytes += buf.length;
    while (turboTimerFixCacheBytes > TURBO_TIMER_FIX_CACHE_MAX_TOTAL && turboTimerFixCache.size > 0) {
        const oldest = turboTimerFixCache.keys().next().value;
        turboTimerFixCacheDrop(oldest);
    }
}

const turboStats = {
    ram: 0,
    disk: 0,
    net: 0,
    dedup: 0,
    h2: 0,
    h1: 0,
    swrQueued: 0,
    swrUpdated: 0,
    dead404: 0,
    liteDroneHits: 0,
    timerFixHits: 0,
    rootStripHits: 0,
    rootPlacesRemoved: 0,
    avatarCacheHits: 0,
    patchedDiskHits: 0,
    layerBlendsRemoved: 0,
    waterRippleHits: 0,
    notifsMuted: 0,
    editableTransferHits: 0,
    errors: 0
};
let turboLastLoggedOps = 0;

function turboStatsTotalOps() {
    return (
        turboStats.ram +
        turboStats.disk +
        turboStats.net +
        turboStats.dedup +
        turboStats.swrUpdated +
        turboStats.dead404 +
        turboStats.liteDroneHits +
        turboStats.timerFixHits +
        turboStats.rootStripHits +
        turboStats.avatarCacheHits +
        turboStats.patchedDiskHits +
        turboStats.waterRippleHits +
        turboStats.errors
    );
}

function turboLogStats(tag) {
    const total = turboStatsTotalOps();
    if (tag !== 'quit' && total === turboLastLoggedOps) return;
    turboLastLoggedOps = total;
    log.info(
        '[tgc-patch][stats][' + tag + '] ' +
        'ram=' + turboStats.ram +
        ' disk=' + turboStats.disk +
        ' net=' + turboStats.net +
        ' dedup=' + turboStats.dedup +
        ' h2=' + turboStats.h2 +
        ' h1=' + turboStats.h1 +
        ' swr=' + turboStats.swrQueued +
        ' upd=' + turboStats.swrUpdated +
        ' dead404=' + turboStats.dead404 +
        ' liteDroneHits=' + turboStats.liteDroneHits +
        ' timerFixHits=' + turboStats.timerFixHits +
        ' rootStripHits=' + turboStats.rootStripHits +
        ' rootPlaces=' + turboStats.rootPlacesRemoved +
        ' avatarCacheHits=' + turboStats.avatarCacheHits +
        ' patchedDisk=' + turboStats.patchedDiskHits +
        ' layerBlends=' + turboStats.layerBlendsRemoved +
        ' waterRipple=' + turboStats.waterRippleHits +
        ' notifsMuted=' + turboStats.notifsMuted +
        ' editableTransferHits=' + turboStats.editableTransferHits +
        ' ramMem=' + (turboRamBytes / 1048576).toFixed(1) + 'MB' +
        ' errors=' + turboStats.errors
    );
}
const TURBO_CDN_HOSTS = new Set(['cdn-sp.tortugasocial.com', 'cdn-s.tortuga.games']);
const TURBO_DEAD_URLS = new Set(['https://content.foto.my.mail.ru/crossdomain.xml']);
const TURBO_READ_HWM = 512 * 1024;
function turboHwmFor(size) {
    const n = Number(size);
    if (!(n > 0)) return 64 * 1024;
    return Math.max(4 * 1024, Math.min(TURBO_READ_HWM, n + 1));
}
const TURBO_SWR_CDN_MS = 24 * 60 * 60 * 1000;
const TURBO_SWR_AVATAR_MS = 7 * 24 * 60 * 60 * 1000;
const TURBO_MAX_BG_REVAL = 2;
const TURBO_MAX_ENGINE_VERSIONS = 2;

const TURBO_RAM_MAX_FILE = 64 * 1024;
const TURBO_RAM_MAX_TOTAL = 4 * 1024 * 1024;
const turboRam = new Map();
let turboRamBytes = 0;

function turboRamDrop(file) {
    const b = turboRam.get(file);
    if (b) {
        turboRamBytes -= b.length;
        turboRam.delete(file);
    }
}

function turboRamPut(file, buf) {
    turboRamDrop(file);
    turboRam.set(file, buf);
    turboRamBytes += buf.length;
    while (turboRamBytes > TURBO_RAM_MAX_TOTAL && turboRam.size > 0) {
        const oldest = turboRam.keys().next().value;
        turboRamDrop(oldest);
    }
}

