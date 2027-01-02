let turboTmpSeq = 0;
let turboCacheRoot = null;
let turboCacheIndex = null;
let turboMeta = {};
let turboMetaDirty = false;
let turboMetaTimer = null;
let turboCleanupScheduled = false;

function turboGetCacheRoot() {
    if (!turboCacheRoot) {
        turboCacheRoot = path.join(app.getPath('userData'), 'SwfFastCache');
    }
    return turboCacheRoot;
}

function turboPatchedDir() {
    return path.join(turboGetCacheRoot(), '_patched');
}

function turboPatchedSig(kind, extra) {
    if (kind === 'pnz') {
        return (
            'v3|pnz|' +
            (TURBO_FIX_SWF_TIMERS ? 1 : 0) + '|' +
            (TURBO_ABC_MEM_CACHES ? 1 : 0) + '|' +
            (TURBO_ABC_WORLD_GC ? 1 : 0) + '|' +
            (TURBO_ABC_WORLD_LAG ? 1 : 0) + '|' +
            (TURBO_ABC_NO_WATER_RIPPLE ? 1 : 0) + '|' +
            (TURBO_EDITABLE_TRANSFER ? 1 : 0) + '|' +
            Array.from(TURBO_MUTE_NOTIFS).sort().join(',')
        );
    }
    if (kind === 'drone') {
        return 'v3|drone|' + (TURBO_LITE_DRONES ? 1 : 0);
    }
    return (
        'v3|swf|' +
        TURBO_SWF_SANITIZE_VER + '|' +
        (TURBO_FIX_SWF_TIMERS ? 1 : 0) + '|' +
        (TURBO_STRIP_LAYER_BLEND ? 1 : 0) + '|' +
        (extra ? 1 : 0)
    );
}

function turboPatchedPath(rel, origSize, sig) {
    const h = require('crypto').createHash('sha1').update(rel + '|' + origSize + '|' + sig).digest('hex');
    return path.join(turboPatchedDir(), h + '.swf');
}

function turboPatchedWriteAsync(dstPath, buf) {
    if (!TURBO_SWF_DISK_CACHE || !dstPath || !buf || buf.length < 16) return;
    try {
        fs.mkdirSync(path.dirname(dstPath), { recursive: true });
        turboTmpSeq += 1;
        const tmp = dstPath + '.tmp.' + process.pid + '.' + turboTmpSeq;
        fs.writeFile(tmp, buf, (err) => {
            if (err) {
                try { fs.unlink(tmp, () => {}); } catch (_) {}
                return;
            }
            fs.rename(tmp, dstPath, (rerr) => {
                if (rerr) {
                    try { fs.unlink(tmp, () => {}); } catch (_) {}
                }
            });
        });
    } catch (_) {}
}

function turboPatchedDropFile(dstPath) {
    if (!dstPath) return;
    try { fs.unlink(dstPath, () => {}); } catch (_) {}
}

function turboMetaPath() {
    return path.join(turboGetCacheRoot(), '_meta.json');
}

function turboEnsureIndex() {
    if (turboCacheIndex !== null) return turboCacheIndex;
    turboCacheIndex = new Map();
    const root = turboGetCacheRoot();
    try {
        if (!fs.existsSync(root)) {
            fs.mkdirSync(root, { recursive: true });
        }
    } catch (_) {
        return turboCacheIndex;
    }

    try {
        const raw = fs.readFileSync(turboMetaPath(), 'utf8');
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === 'object') {
            turboMeta = parsed;
        }
    } catch (_) {
        turboMeta = {};
    }

    let totalIndexedBytes = 0;
    function walk(dir) {
        let entries;
        try {
            entries = fs.readdirSync(dir, { withFileTypes: true });
        } catch (_) {
            return;
        }
        for (let i = 0; i < entries.length; i++) {
            const ent = entries[i];
            const full = path.join(dir, ent.name);
            if (ent.isDirectory()) {
                if (ent.name === '_patched') continue;
                walk(full);
            } else if (ent.isFile()) {
                if (ent.name === '_meta.json' || ent.name.indexOf('.tmp.') >= 0) continue;
                try {
                    const st = fs.statSync(full);
                    if (st.size > 0) {
                        turboCacheIndex.set(full, st.size);
                        totalIndexedBytes += st.size;
                    }
                } catch (_) {}
            }
        }
    }
    walk(root);
    log.info('[tgc-patch][cache] indexed ' + turboCacheIndex.size + ' files (' + (totalIndexedBytes / 1048576).toFixed(1) + ' MB)');

    if (!turboCleanupScheduled) {
        turboCleanupScheduled = true;
        const t = setTimeout(turboMaintenanceCleanup, 15000);
        if (t.unref) t.unref();
        const st = setInterval(() => turboLogStats('60s'), 60000);
        if (st.unref) st.unref();
        app.on('before-quit', () => {
            turboFlushMetaSync();
            turboLogStats('quit');
        });
    }
    return turboCacheIndex;
}

function turboMarkMetaDirty() {
    turboMetaDirty = true;
    if (!turboMetaTimer) {
        turboMetaTimer = setTimeout(() => {
            turboMetaTimer = null;
            turboFlushMetaAsync();
        }, 10000);
        if (turboMetaTimer.unref) turboMetaTimer.unref();
    }
}

function turboFlushMetaAsync() {
    if (!turboMetaDirty) return;
    turboMetaDirty = false;
    try {
        const mp = turboMetaPath();
        const tmp = mp + '.tmp.' + process.pid;
        const data = JSON.stringify(turboMeta);
        fs.writeFile(tmp, data, 'utf8', (err) => {
            if (!err) {
                fs.rename(tmp, mp, () => {});
            }
        });
    } catch (_) {}
}

function turboFlushMetaSync() {
    if (!turboMetaDirty) return;
    turboMetaDirty = false;
    try {
        const mp = turboMetaPath();
        const tmp = mp + '.tmp.' + process.pid;
        fs.writeFileSync(tmp, JSON.stringify(turboMeta), 'utf8');
        fs.renameSync(tmp, mp);
    } catch (_) {}
}

function turboParseVerTuple(str) {
    return str.split('.').map((n) => parseInt(n, 10) || 0);
}

function turboCmpVer(a, b) {
    const va = turboParseVerTuple(a);
    const vb = turboParseVerTuple(b);
    const len = Math.max(va.length, vb.length);
    for (let i = 0; i < len; i++) {
        const da = va[i] || 0;
        const db = vb[i] || 0;
        if (da !== db) return da - db;
    }
    return 0;
}

function turboMaintenanceCleanup() {
    const root = turboGetCacheRoot();
    const families = new Map();
    const md5Families = new Map();
    let tmpDeleted = 0;
    let oldVerDeleted = 0;

    function walk(dir) {
        let entries;
        try {
            entries = fs.readdirSync(dir, { withFileTypes: true });
        } catch (_) {
            return;
        }
        for (let i = 0; i < entries.length; i++) {
            const ent = entries[i];
            const full = path.join(dir, ent.name);
            if (ent.isDirectory()) {
                if (ent.name === '_patched') continue;
                walk(full);
            } else if (ent.isFile()) {
                if (ent.name.indexOf('.tmp.') >= 0) {
                    try { fs.unlinkSync(full); tmpDeleted += 1; } catch (_) {}
                    continue;
                }
                const m5 = ent.name.match(/^(.+)_([0-9a-f]{32})(\.[a-z0-9]+)$/i);
                if (m5) {
                    const key5 = path.join(dir, m5[1] + m5[3]).toLowerCase();
                    let l5 = md5Families.get(key5);
                    if (!l5) {
                        l5 = [];
                        md5Families.set(key5, l5);
                    }
                    let mt = 0;
                    try { mt = fs.statSync(full).mtimeMs; } catch (_) {}
                    l5.push({ mt: mt, full: full });
                    continue;
                }
                const m = ent.name.match(/^(.+?)_(\d+\.\d+\.\d+)(\.[a-z0-9]+)$/i);
                if (m) {
                    const key = path.join(dir, m[1] + m[3]).toLowerCase();
                    let list = families.get(key);
                    if (!list) {
                        list = [];
                        families.set(key, list);
                    }
                    list.push({ ver: m[2], full: full });
                }
            }
        }
    }
    walk(root);

    md5Families.forEach((list) => {
        if (list.length <= TURBO_MAX_ENGINE_VERSIONS) return;
        list.sort((a, b) => b.mt - a.mt);
        for (let i = TURBO_MAX_ENGINE_VERSIONS; i < list.length; i++) {
            const oldFile = list[i].full;
            try { fs.unlinkSync(oldFile); oldVerDeleted += 1; } catch (_) {}
            turboRamDrop(oldFile);
            if (turboCacheIndex) turboCacheIndex.delete(oldFile);
            const rel = path.relative(root, oldFile).replace(/\\/g, '/');
            if (turboMeta[rel]) {
                delete turboMeta[rel];
                turboMarkMetaDirty();
            }
        }
    });

    families.forEach((list) => {
        if (list.length <= TURBO_MAX_ENGINE_VERSIONS) return;
        list.sort((a, b) => turboCmpVer(b.ver, a.ver));
        for (let i = TURBO_MAX_ENGINE_VERSIONS; i < list.length; i++) {
            const oldFile = list[i].full;
            try { fs.unlinkSync(oldFile); oldVerDeleted += 1; } catch (_) {}
            if (turboCacheIndex) turboCacheIndex.delete(oldFile);
            const rel = path.relative(root, oldFile).replace(/\\/g, '/');
            if (turboMeta[rel]) {
                delete turboMeta[rel];
                turboMarkMetaDirty();
            }
        }
    });
    if (tmpDeleted > 0 || oldVerDeleted > 0) {
        log.info('[tgc-patch][cleanup] removed tmp=' + tmpDeleted + ', oldVersions=' + oldVerDeleted);
    }

    // Clean up _patched disk cache tmp files and enforce total size cap (LRU by atime/mtime).
    const pdir = turboPatchedDir();
    try {
        if (fs.existsSync(pdir)) {
            const pEntries = fs.readdirSync(pdir, { withFileTypes: true });
            const pFiles = [];
            let pTotal = 0;
            for (let i = 0; i < pEntries.length; i++) {
                const ent = pEntries[i];
                if (!ent.isFile()) continue;
                const full = path.join(pdir, ent.name);
                if (ent.name.indexOf('.tmp.') >= 0) {
                    try { fs.unlinkSync(full); } catch (_) {}
                    continue;
                }
                if (ent.name.endsWith('.swf')) {
                    try {
                        const st = fs.statSync(full);
                        pFiles.push({ full: full, size: st.size, ts: Math.max(st.atimeMs || 0, st.mtimeMs || 0) });
                        pTotal += st.size;
                    } catch (_) {}
                }
            }
            if (pTotal > TURBO_PATCHED_DISK_MAX_TOTAL) {
                pFiles.sort((a, b) => a.ts - b.ts);
                for (let i = 0; i < pFiles.length && pTotal > TURBO_PATCHED_DISK_MAX_TOTAL; i++) {
                    try {
                        fs.unlinkSync(pFiles[i].full);
                        pTotal -= pFiles[i].size;
                    } catch (_) {}
                }
            }
        }
    } catch (_) {}
}

function turboMimeFor(filePath) {
    const lower = filePath.toLowerCase();
    if (lower.endsWith('.swf')) return 'application/x-shockwave-flash';
    if (lower.endsWith('.abz')) return 'application/octet-stream';
    if (lower.endsWith('.zip')) return 'application/zip';
    if (lower.endsWith('.xml')) return 'application/xml; charset=utf-8';
    if (lower.endsWith('.json')) return 'application/json; charset=utf-8';
    if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
    if (lower.endsWith('.png')) return 'image/png';
    if (lower.endsWith('.webp')) return 'image/webp';
    if (lower.endsWith('.gif')) return 'image/gif';
    if (lower.endsWith('.mp3')) return 'audio/mpeg';
    return 'application/octet-stream';
}

function turboIsAvatarHost(host) {
    return (
        host.endsWith('.userapi.com') ||
        host.endsWith('.vkuserphoto.ru') ||
        host.endsWith('.mycdn.me') ||
        host === 'filin.mail.ru' ||
        host.endsWith('.userapi.ru')
    );
}

function turboHashName(urlStr, ext) {
    const h = require('crypto').createHash('sha1').update(urlStr).digest('hex');
    return h.substr(0, 2) + '/' + h + (ext && /^\.[a-z0-9]{1,5}$/.test(ext) ? ext : '.jpg');
}

function turboIsQueryAvatar(host, lowerPath, search) {
    if (!search || search.length < 8) return false;
    if (host.endsWith('.mycdn.me') && lowerPath === '/i') return true;
    if (host === 'filin.mail.ru' && lowerPath === '/pic') return true;
    return false;
}

function turboHasSafeSegments(p) {
    const parts = p.split('/').filter(Boolean);
    if (parts.length === 0) return null;
    for (let i = 0; i < parts.length; i++) {
        if (parts[i] === '..' || parts[i] === '.') return null;
    }
    return parts;
}

function turboClassifyCache(urlStr) {
    try {
        const parsed = URL.parse(urlStr);
        if (!parsed || !parsed.hostname) return null;
        const host = parsed.hostname.toLowerCase();
        const p = parsed.pathname || '';
        const lower = p.toLowerCase();

        // CDN static assets (shared namespace between primary CDN and official mirror).
        if (TURBO_CDN_HOSTS.has(host)) {
            if (lower.indexOf('resourceversionstandalone.json') >= 0) return null;
            const okExt =
                lower.endsWith('.swf') ||
                lower.endsWith('.abz') ||
                lower.endsWith('.zip') ||
                lower.endsWith('.jpg') ||
                lower.endsWith('.jpeg') ||
                lower.endsWith('.png') ||
                lower.endsWith('.webp') ||
                lower.endsWith('.gif') ||
                lower.endsWith('.mp3') ||
                lower.endsWith('.xml') ||
                lower.endsWith('.json');
            if (!okExt) return null;
            const parts = turboHasSafeSegments(p);
            if (!parts) return null;
            const file = path.join(turboGetCacheRoot(), ...parts);
            const rel = parts.join('/');
            const base = parts[parts.length - 1];
            const isImmutable =
                /_[0-9a-fA-F]{32}\.[a-z0-9]+$/i.test(base) ||
                /_\d+\.\d+\.\d+\.[a-z0-9]+$/i.test(base);
            if (isImmutable) {
                return { file: file, rel: rel, tier: 'immutable', h2: true, swrMs: 0, host: host };
            }
            const baseLower = base.toLowerCase();
            const isEntryCfg =
                (baseLower.indexOf('appconfig') >= 0 && baseLower.endsWith('.xml')) ||
                baseLower === 'versions.json' ||
                baseLower === 'pnz-island.swf';
            if (isEntryCfg) {
                return { file: file, rel: rel, tier: 'revalidate', h2: true, swrMs: 0, host: host };
            }
            return { file: file, rel: rel, tier: 'swr', h2: true, swrMs: TURBO_SWR_CDN_MS, host: host };
        }

        // Social avatar thumbnails (cached to prevent re-downloading every time Friends opens).
        if (turboIsAvatarHost(host)) {
            const okImg =
                lower.endsWith('.jpg') ||
                lower.endsWith('.jpeg') ||
                lower.endsWith('.png') ||
                lower.endsWith('.webp') ||
                lower.endsWith('.gif');
            if (!okImg) {
                if (turboIsQueryAvatar(host, lower, parsed.search)) {
                    const hname = turboHashName(urlStr, '.jpg');
                    return {
                        file: path.join(turboGetCacheRoot(), '_avatars', hname),
                        rel: '_avatars/' + hname, tier: 'swr', h2: false, swrMs: TURBO_SWR_AVATAR_MS, host: host
                    };
                }
                return null;
            }
            const parts = turboHasSafeSegments(p);
            if (!parts) return null;
            const joined = parts.join('/');
            if (joined.length > 120) {
                const hname = turboHashName(urlStr, path.extname(lower));
                return {
                    file: path.join(turboGetCacheRoot(), '_avatars', hname),
                    rel: '_avatars/' + hname, tier: 'swr', h2: false, swrMs: TURBO_SWR_AVATAR_MS, host: host
                };
            }
            const rel = '_avatars/' + host + '/' + joined;
            const file = path.join(turboGetCacheRoot(), '_avatars', host, ...parts);
            return { file: file, rel: rel, tier: 'swr', h2: false, swrMs: TURBO_SWR_AVATAR_MS, host: host };
        }

        if (turboIsQueryAvatar(host, lower, parsed.search)) {
            const hname = turboHashName(urlStr, '.jpg');
            return {
                file: path.join(turboGetCacheRoot(), '_avatars', hname),
                rel: '_avatars/' + hname, tier: 'swr', h2: false, swrMs: TURBO_SWR_AVATAR_MS, host: host
            };
        }

        return null;
    } catch (_) {
        return null;
    }
}

function turboClearCacheNow() {
    turboRam.clear();
    turboRamBytes = 0;
    turboLiteDroneCache.clear();
    turboTimerFixCache.clear();
    turboTimerFixCacheBytes = 0;
    if (turboCacheIndex) turboCacheIndex.clear();
    turboMeta = {};
    turboMetaDirty = false;
    if (turboMetaTimer) {
        clearTimeout(turboMetaTimer);
        turboMetaTimer = null;
    }
    const root = turboGetCacheRoot();
    try {
        if (fs.existsSync(root)) {
            if (fs.rmdirSync) {
                try {
                    fs.rmdirSync(root, { recursive: true });
                } catch (_) {
                    const rmDir = (dir) => {
                        let ents = [];
                        try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return; }
                        for (let i = 0; i < ents.length; i++) {
                            const full = path.join(dir, ents[i].name);
                            if (ents[i].isDirectory()) rmDir(full);
                            else { try { fs.unlinkSync(full); } catch (_) {} }
                        }
                        try { fs.rmdirSync(dir); } catch (_) {}
                    };
                    rmDir(root);
                }
            }
        }
    } catch (_) {}
    try { fs.mkdirSync(root, { recursive: true }); } catch (_) {}
    log.info('[tgc-patch][cache] cleared SwfFastCache + RAM + lite-drones');
}

