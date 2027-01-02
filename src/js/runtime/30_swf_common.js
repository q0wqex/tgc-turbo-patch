function turboIsVipDroneEntry(entry) {
    return !!(
        TURBO_LITE_DRONES &&
        turboZlib &&
        entry &&
        entry.rel &&
        entry.rel.toLowerCase().endsWith('/swf/furniture/vip2/vipdrone.swf')
    );
}

function turboIsTimerFixCandidate(entry) {
    if ((!TURBO_FIX_SWF_TIMERS && !TURBO_STRIP_LAYER_BLEND) || !turboZlib || !entry || !entry.rel) return false;
    const rel = entry.rel.toLowerCase();
    return rel.endsWith('.swf') && rel.indexOf('/swf/') >= 0 && rel.indexOf('/app/') < 0 && !turboIsVipDroneEntry(entry);
}

function turboIsRootStripCandidate(entry) {
    if (!TURBO_FIX_SWF_TIMERS || !turboIsTimerFixCandidate(entry)) return false;
    const rel = entry.rel.toLowerCase();
    return rel.indexOf('preloader') < 0 && rel.indexOf('promo') < 0;
}

function turboIsAvatarCacheCandidate(entry) {
    if ((!TURBO_FIX_SWF_TIMERS && !TURBO_HIDE_INFO_NOTIFS && !TURBO_EDITABLE_TRANSFER && !TURBO_BRIDGE && !TURBO_ABC_NO_WATER_RIPPLE) || !turboZlib || !entry || !entry.rel) return false;
    const rel = entry.rel.toLowerCase();
    return rel.indexOf('/app/pnz-city_') >= 0 && rel.endsWith('.swf');
}

function turboInflateSwfBodyAsync(rawBuf, cb) {
    try {
        if (!turboZlib || !rawBuf || rawBuf.length < 16) {
            cb(null, 0);
            return;
        }
        const sig = rawBuf.toString('ascii', 0, 3);
        const ver = rawBuf[3];
        if (ver < 8 || (sig !== 'CWS' && sig !== 'FWS')) {
            cb(null, 0);
            return;
        }
        if (sig === 'CWS') {
            turboZlib.inflate(rawBuf.slice(8), (err, body) => {
                if (err || !body || body.length < 12) {
                    cb(null, 0);
                } else {
                    cb(body, ver);
                }
            });
            return;
        }
        const body = rawBuf.slice(8);
        cb(body.length >= 12 ? body : null, ver);
    } catch (_) {
        cb(null, 0);
    }
}

function turboEncodeSwfTag(tc, payload) {
    const n = payload.length;
    if (n < 0x3f) {
        const hdr = Buffer.allocUnsafe(2);
        hdr.writeUInt16LE((tc << 6) | n, 0);
        return [hdr, payload];
    }
    const hdr = Buffer.allocUnsafe(6);
    hdr.writeUInt16LE((tc << 6) | 0x3f, 0);
    hdr.writeUInt32LE(n, 2);
    return [hdr, payload];
}
