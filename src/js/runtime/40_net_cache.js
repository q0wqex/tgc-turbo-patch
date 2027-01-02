const turboHttpsAgent = new https.Agent({ keepAlive: true, maxSockets: 16 });
const turboH2Sessions = new Map();
const turboH2DisabledOrigins = new Set();
const turboInFlight = new Map();
const turboRevalActive = new Set();
const turboRevalQueue = [];
let turboRevalRunning = 0;
function turboMakeOnceCallback(callback) {
    let called = false;
    return (resp) => {
        if (called) return;
        called = true;
        callback(resp);
    };
}

function turboNetErrorCode(err) {
    const c = err && err.code;
    if (typeof c === 'number') return c;
    if (c === 'ENOENT') return -6;
    if (c === 'ENOTFOUND' || c === 'EAI_AGAIN') return -105;
    if (c === 'ECONNREFUSED') return -102;
    if (c === 'ECONNRESET' || c === 'EPIPE' || c === 'ECONNABORTED') return -101;
    if (c === 'ETIMEDOUT' || c === 'ESOCKETTIMEDOUT') return -118;
    if (c === 'CERT_HAS_EXPIRED' || c === 'UNABLE_TO_VERIFY_LEAF_SIGNATURE' || c === 'DEPTH_ZERO_SELF_SIGNED_CERT' || c === 'ERR_TLS_CERT_ALTNAME_INVALID') return -200;
    return -2;
}

function turboPipeToPassThrough(body) {
    const out = new PassThrough();
    let ended = false;
    body.on('end', () => { ended = true; });
    body.on('error', () => {
        ended = true;
        if (!out.destroyed) out.end();
    });
    out.on('close', () => {
        if (!ended && body && !body.destroyed && typeof body.destroy === 'function') {
            try { body.destroy(); } catch (_) {}
        }
    });
    body.pipe(out);
    return out;
}

const TURBO_HOP_BY_HOP = new Set([
    'connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization',
    'proxy-connection', 'te', 'trailers', 'transfer-encoding', 'upgrade'
]);
const TURBO_CONDITIONAL_REQ = new Set([
    'if-none-match', 'if-modified-since', 'if-range', 'range', 'cache-control', 'pragma'
]);

function turboFilterReqHeaders(srcHeaders, keepContentLength, forceIdentity, stripConditional) {
    const out = {};
    if (srcHeaders && typeof srcHeaders === 'object') {
        const keys = Object.keys(srcHeaders);
        for (let i = 0; i < keys.length; i++) {
            const k = keys[i];
            const lk = k.toLowerCase();
            if (lk.startsWith(':')) continue;
            if (lk === 'host' || lk === 'expect' || TURBO_HOP_BY_HOP.has(lk)) continue;
            if (!keepContentLength && lk === 'content-length') continue;
            if (stripConditional && TURBO_CONDITIONAL_REQ.has(lk)) continue;
            if (forceIdentity && lk === 'accept-encoding') continue;
            out[lk] = srcHeaders[k];
        }
    }
    if (forceIdentity) {
        out['accept-encoding'] = 'identity';
    }
    return out;
}

function turboCopyRespHeaders(headers) {
    const out = {};
    if (!headers) return out;
    const keys = Object.keys(headers);
    for (let i = 0; i < keys.length; i++) {
        const k = keys[i];
        const lk = k.toLowerCase();
        if (lk.startsWith(':') || TURBO_HOP_BY_HOP.has(lk)) continue;
        out[k] = headers[k];
    }
    return out;
}

function turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb) {
    turboRamDrop(entry.file);
    if (turboCacheIndex) turboCacheIndex.delete(entry.file);
    if (turboInFlight.has(entry.file)) {
        const fwdHeaders = turboFilterReqHeaders(reqHeaders, false, false, false);
        turboFetchHttps(urlStr, fwdHeaders, (code, headers, body) => {
            safeCb({ statusCode: code, headers: headers, data: turboPipeToPassThrough(body) });
        }, (err) => {
            safeCb({ error: turboNetErrorCode(err) });
        }, true);
        return;
    }
    turboStreamAndCache(entry, urlStr, reqHeaders, safeCb, 0);
}

function turboSetContentLengthHeader(headers, len) {
    const out = {};
    if (headers) {
        const keys = Object.keys(headers);
        for (let i = 0; i < keys.length; i++) {
            const k = keys[i];
            if (k.toLowerCase() === 'content-length') continue;
            out[k] = headers[k];
        }
    }
    out['content-length'] = String(len);
    return out;
}

function turboServePatchedDisk(patchedPath, entry, safeCb, onMiss, opts) {
    if (!TURBO_SWF_DISK_CACHE || !patchedPath) {
        onMiss();
        return;
    }
    fs.stat(patchedPath, (err, st) => {
        if (err || !st || !(st.size > 0)) {
            onMiss();
            return;
        }
        if (opts && opts.needBridge && TURBO_BRIDGE && turboBridgeGetPort(false) > 0) {
            fs.readFile(patchedPath, (rerr, buf) => {
                if (rerr || !buf || buf.length !== st.size) {
                    onMiss();
                    return;
                }
                turboStats.patchedDiskHits += 1;
                if (opts.logTag) {
                    log.info('[tgc-patch][patched-cache] HIT ' + opts.logTag + ' ' + entry.rel + ' (' + Math.round(buf.length / 1024) + ' KB)');
                }
                turboBridgeTransformSwf(buf, entry.rel, (outBuf) => {
                    const mem = new PassThrough();
                    mem.end(outBuf);
                    safeCb({
                        statusCode: 200,
                        headers: {
                            'content-type': turboMimeFor(entry.file),
                            'content-length': String(outBuf.length),
                            'access-control-allow-origin': '*'
                        },
                        data: mem
                    });
                });
            });
            return;
        }
        const stream = fs.createReadStream(patchedPath, { highWaterMark: turboHwmFor(st.size) });
        let opened = false;
        stream.once('open', () => {
            opened = true;
            turboStats.patchedDiskHits += 1;
            if (opts && opts.logTag) {
                log.info('[tgc-patch][patched-cache] HIT ' + opts.logTag + ' ' + entry.rel + ' (' + Math.round(st.size / 1024) + ' KB)');
            }
            safeCb({
                statusCode: 200,
                headers: {
                    'content-type': turboMimeFor(entry.file),
                    'content-length': String(st.size),
                    'access-control-allow-origin': '*'
                },
                data: stream
            });
        });
        stream.once('error', () => {
            if (!opened) onMiss();
        });
    });
}

function turboServeFromDisk(entry, size, safeCb, urlStr, reqHeaders) {
    if (turboIsVipDroneEntry(entry)) {
        const cached = turboLiteDroneCache.get(entry.file);
        if (cached && cached.origSize === size) {
            turboStats.liteDroneHits += 1;
            const mem = new PassThrough();
            mem.end(cached.buf);
            safeCb({
                statusCode: 200,
                headers: {
                    'content-type': turboMimeFor(entry.file),
                    'content-length': String(cached.buf.length),
                    'access-control-allow-origin': '*'
                },
                data: mem
            });
            return;
        }
        const dronePatchedPath = turboPatchedPath(entry.rel, size, turboPatchedSig('drone'));
        turboServePatchedDisk(dronePatchedPath, entry, safeCb, () => {
            fs.readFile(entry.file, (err, rawBuf) => {
                if (err || rawBuf.length !== size) {
                    if (urlStr) {
                        turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb);
                    } else {
                        turboRamDrop(entry.file);
                        turboLiteDroneCache.delete(entry.file);
                        if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                        safeCb({ error: -6 });
                    }
                    return;
                }
                const t0 = Date.now();
                turboOptimizeVipDroneSwfAsync(rawBuf, (optBuf) => {
                    const finalBuf = optBuf || rawBuf;
                    if (optBuf) {
                        turboLiteDroneCache.set(entry.file, { origSize: size, buf: optBuf });
                        turboPatchedWriteAsync(dronePatchedPath, optBuf);
                        turboStats.liteDroneHits += 1;
                        log.info(
                            '[tgc-patch][lite-drones] ' + entry.rel + ' ' +
                            Math.round(rawBuf.length / 1024) + ' KB -> ' +
                            Math.round(optBuf.length / 1024) + ' KB (' + (Date.now() - t0) + ' ms)'
                        );
                    } else {
                        log.warn('[tgc-patch][lite-drones] optimization failed for ' + entry.rel + ', serving original');
                    }
                    const mem = new PassThrough();
                    mem.end(finalBuf);
                    safeCb({
                        statusCode: 200,
                        headers: {
                            'content-type': turboMimeFor(entry.file),
                            'content-length': String(finalBuf.length),
                            'access-control-allow-origin': '*'
                        },
                        data: mem
                    });
                });
            });
        }, { logTag: 'lite-drones' });
        return;
    }
    if (turboIsAvatarCacheCandidate(entry)) {
        const pnzPatchedPath = turboPatchedPath(entry.rel, size, turboPatchedSig('pnz'));
        turboServePatchedDisk(pnzPatchedPath, entry, safeCb, () => {
            fs.readFile(entry.file, (err, rawBuf) => {
                if (err || rawBuf.length !== size) {
                    if (urlStr) {
                        turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb);
                    } else {
                        turboRamDrop(entry.file);
                        if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                        safeCb({ error: -6 });
                    }
                    return;
                }
                const t0 = Date.now();
                turboFixAvatarCacheAsync(rawBuf, (res) => {
                    const finalBuf = res ? res.buf : rawBuf;
                    if (res) {
                        if (res.newLimit > 0) turboStats.avatarCacheHits += 1;
                        if (res.waterRipple > 0) turboStats.waterRippleHits += 1;
                        if (res.mutedNotifs > 0) turboStats.notifsMuted += res.mutedNotifs;
                        if (res.editableTransfer > 0) turboStats.editableTransferHits += 1;
                        turboPatchedWriteAsync(pnzPatchedPath, res.buf);
                        log.info(
                            '[tgc-patch][pnz-city] ' + entry.rel +
                            (res.newLimit > 0 ? ' maxSkeletons ' + res.origLimit + ' -> ' + res.newLimit : '') +
                            (res.furnNewLimit > 0 ? ' furnitureCache ' + res.furnOrigLimit + ' -> ' + res.furnNewLimit : '') +
                            (res.iconNewLimit > 0 ? ' iconCache ' + res.iconOrigLimit + ' -> ' + res.iconNewLimit : '') +
                            (res.worldGc > 0 ? ' worldGc=1' : '') +
                            (res.maxLagClamp > 0 ? ' maxLagClamp=1' : '') +
                            (res.waterRipple > 0 ? ' waterRipple=1' : '') +
                            (res.mutedNotifs > 0 ? ' mutedNotifs=' + res.mutedNotifs : '') +
                            (res.editableTransfer > 0 ? ' editableTransfer=1' : '') +
                            ' (' + (Date.now() - t0) + ' ms)'
                        );
                    } else {
                        turboStats.disk += 1;
                    }
                    turboBridgeTransformSwf(finalBuf, entry.rel, (outBuf) => {
                        const mem = new PassThrough();
                        mem.end(outBuf);
                        safeCb({
                            statusCode: 200,
                            headers: {
                                'content-type': turboMimeFor(entry.file),
                                'content-length': String(outBuf.length),
                                'access-control-allow-origin': '*'
                            },
                            data: mem
                        });
                    });
                });
            });
        }, { needBridge: true, logTag: 'pnz-city' });
        return;
    }
    if (turboIsTimerFixCandidate(entry)) {
        const meta = turboMeta[entry.rel];
        const canStripRoot = turboIsRootStripCandidate(entry);
        const slb = TURBO_STRIP_LAYER_BLEND ? 1 : 0;
        if (!meta || meta.ts !== size || meta.tv !== TURBO_SWF_SANITIZE_VER || meta.slb !== slb || meta.tf !== 0) {
            const cached = turboTimerFixCache.get(entry.file);
            if (cached && cached.origSize === size) {
                turboTimerFixCache.delete(entry.file);
                turboTimerFixCache.set(entry.file, cached);
                if (cached.hasTimers) turboStats.timerFixHits += 1;
                if (cached.rootPlaces > 0) {
                    turboStats.rootStripHits += 1;
                    turboStats.rootPlacesRemoved += cached.rootPlaces;
                }
                const mem = new PassThrough();
                mem.end(cached.buf);
                safeCb({
                    statusCode: 200,
                    headers: {
                        'content-type': turboMimeFor(entry.file),
                        'content-length': String(cached.buf.length),
                        'access-control-allow-origin': '*'
                    },
                    data: mem
                });
                return;
            }
            const swfPatchedPath = (TURBO_SWF_DISK_CACHE && size >= TURBO_PATCHED_DISK_MIN_ORIG)
                ? turboPatchedPath(entry.rel, size, turboPatchedSig('swf', canStripRoot))
                : null;
            turboServePatchedDisk(swfPatchedPath, entry, safeCb, () => {
                fs.readFile(entry.file, (err, rawBuf) => {
                    if (err || rawBuf.length !== size) {
                        if (urlStr) {
                            turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb);
                        } else {
                            turboRamDrop(entry.file);
                            turboTimerFixCacheDrop(entry.file);
                            if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                            safeCb({ error: -6 });
                        }
                        return;
                    }
                    const t0 = Date.now();
                    turboFixSwfTimersAsync(rawBuf, canStripRoot, TURBO_STRIP_LAYER_BLEND, (res) => {
                        const prev = turboMeta[entry.rel] || {};
                        turboMeta[entry.rel] = Object.assign({}, prev, { ts: size, tf: res ? 1 : 0, tv: TURBO_SWF_SANITIZE_VER, slb: slb });
                        turboMarkMetaDirty();
                        if (res) {
                            const hasTimers = res.closures > 0 || res.forks > 0;
                            turboTimerFixCachePut(entry.file, size, res.buf, { hasTimers: hasTimers, rootPlaces: res.rootPlaces });
                            if (swfPatchedPath) turboPatchedWriteAsync(swfPatchedPath, res.buf);
                            if (hasTimers) turboStats.timerFixHits += 1;
                            if (res.layerBlendsRemoved > 0) turboStats.layerBlendsRemoved += res.layerBlendsRemoved;
                            if (res.rootPlaces > 0 || res.rootFramesCollapsed > 0) {
                                turboStats.rootStripHits += 1;
                                turboStats.rootPlacesRemoved += res.rootPlaces;
                            }
                            if (hasTimers || res.rootFramesCollapsed > 0 || res.layerBlendsRemoved > 0) {
                                log.info(
                                    '[tgc-patch][fix-timers] ' + entry.rel +
                                    ' closures=' + res.closures +
                                    ' forks=' + res.forks +
                                    ' rootPlaces=' + res.rootPlaces +
                                    ' framesCollapsed=' + res.rootFramesCollapsed +
                                    (res.layerBlendsRemoved > 0 ? ' layerBlends=' + res.layerBlendsRemoved : '') +
                                    ' (' + (Date.now() - t0) + ' ms)'
                                );
                            }
                            const mem = new PassThrough();
                            mem.end(res.buf);
                            safeCb({
                                statusCode: 200,
                                headers: {
                                    'content-type': turboMimeFor(entry.file),
                                    'content-length': String(res.buf.length),
                                    'access-control-allow-origin': '*'
                                },
                                data: mem
                            });
                            return;
                        }
                        turboStats.disk += 1;
                        if (size > 0 && size <= TURBO_RAM_MAX_FILE) {
                            turboRamPut(entry.file, rawBuf);
                        }
                        const mem = new PassThrough();
                        mem.end(rawBuf);
                        safeCb({
                            statusCode: 200,
                            headers: {
                                'content-type': turboMimeFor(entry.file),
                                'content-length': String(rawBuf.length),
                                'access-control-allow-origin': '*'
                            },
                            data: mem
                        });
                    });
                });
            });
            return;
        }
    }
    const hdrs = {
        'content-type': turboMimeFor(entry.file),
        'content-length': String(size),
        'access-control-allow-origin': '*'
    };
    const hot = turboRam.get(entry.file);
    if (hot && hot.length === size) {
        turboStats.ram += 1;
        turboRam.delete(entry.file);
        turboRam.set(entry.file, hot);
        const mem = new PassThrough();
        mem.end(hot);
        safeCb({ statusCode: 200, headers: hdrs, data: mem });
        return;
    }
    if (size > 0 && size <= TURBO_RAM_MAX_FILE) {
        fs.readFile(entry.file, (err, buf) => {
            if (err || buf.length !== size) {
                if (urlStr) {
                    turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb);
                } else {
                    turboRamDrop(entry.file);
                    if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                    safeCb({ error: -6 });
                }
                return;
            }
            turboStats.disk += 1;
            turboRamPut(entry.file, buf);
            const mem = new PassThrough();
            mem.end(buf);
            safeCb({ statusCode: 200, headers: hdrs, data: mem });
        });
        return;
    }
    const stream = fs.createReadStream(entry.file, { highWaterMark: turboHwmFor(size) });
    let opened = false;
    stream.once('open', () => {
        opened = true;
        turboStats.disk += 1;
        safeCb({
            statusCode: 200,
            headers: hdrs,
            data: stream
        });
    });
    stream.once('error', () => {
        if (!opened) {
            if (urlStr) {
                turboFallbackToNetwork(entry, urlStr, reqHeaders, safeCb);
            } else {
                turboRamDrop(entry.file);
                if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                safeCb({ error: -6 });
            }
        } else {
            if (turboCacheIndex) turboCacheIndex.delete(entry.file);
        }
    });
}

function turboUpdateMeta(entry, headers, size) {
    const prev = turboMeta[entry.rel] || {};
    turboMeta[entry.rel] = {
        e: (headers && headers['etag']) || prev.e || '',
        m: (headers && headers['last-modified']) || prev.m || '',
        c: Date.now(),
        s: size
    };
    turboMarkMetaDirty();
}

function turboGetH2Session(origin) {
    if (!TURBO_USE_HTTP2 || !turboHttp2 || turboH2DisabledOrigins.has(origin)) return null;
    let sess = turboH2Sessions.get(origin);
    if (sess && !sess.closed && !sess.destroyed) return sess;
    try {
        sess = turboHttp2.connect(origin);
        sess.unref();
        const drop = () => {
            if (turboH2Sessions.get(origin) === sess) {
                turboH2Sessions.delete(origin);
            }
        };
        sess.on('error', () => {
            turboH2DisabledOrigins.add(origin);
            log.warn('[tgc-patch][http2] disabled for ' + origin + ' (session error), using HTTP/1.1');
            drop();
        });
        sess.on('close', drop);
        sess.on('goaway', drop);
        turboH2Sessions.set(origin, sess);
        log.info('[tgc-patch][http2] connected ' + origin);
        return sess;
    } catch (_) {
        turboH2DisabledOrigins.add(origin);
        log.warn('[tgc-patch][http2] disabled for ' + origin + ' (connect error), using HTTP/1.1');
        return null;
    }
}

function turboFetchHttps(urlStr, reqHeaders, onResponse, onError, allowRetry) {
    const parsed = URL.parse(urlStr);
    const useAgent = allowRetry !== false ? turboHttpsAgent : false;
    const opts = {
        protocol: parsed.protocol,
        hostname: parsed.hostname,
        port: parsed.port,
        path: parsed.path,
        method: 'GET',
        headers: reqHeaders,
        agent: useAgent
    };
    let done = false;
    let responded = false;
    const req = https.request(opts, (resp) => {
        if (done) {
            resp.resume();
            return;
        }
        responded = true;
        done = true;
        req.setTimeout(0);
        onResponse(resp.statusCode, turboCopyRespHeaders(resp.headers), resp, () => resp.complete);
    });
    req.setTimeout(20000, () => {
        if (!responded) {
            const err = new Error('Request timeout');
            err.code = 'ETIMEDOUT';
            try { req.destroy(err); } catch (_) {}
        }
    });
    req.on('error', (err) => {
        if (done || responded) return;
        done = true;
        // Retry once on a fresh socket if a pooled keep-alive socket went stale.
        if (useAgent !== false) {
            turboFetchHttps(urlStr, reqHeaders, onResponse, onError, false);
            return;
        }
        onError(err);
    });
    req.end();
}

function turboFetchWithH2Fallback(urlStr, reqHeaders, useH2, onResponse, onError) {
    if (!useH2 || !TURBO_USE_HTTP2 || !turboHttp2) {
        turboStats.h1 += 1;
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError, true);
        return;
    }
    const parsed = URL.parse(urlStr);
    const origin = parsed.protocol + '//' + parsed.host;
    if (turboH2DisabledOrigins.has(origin)) {
        turboStats.h1 += 1;
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError, true);
        return;
    }
    const sess = turboGetH2Session(origin);
    if (!sess) {
        turboStats.h1 += 1;
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError, true);
        return;
    }
    let responded = false;
    let fellBack = false;
    let timer = null;
    let h2Req;
    const fallback = () => {
        if (responded || fellBack) return;
        fellBack = true;
        if (timer) { clearTimeout(timer); timer = null; }
        turboH2DisabledOrigins.add(origin);
        log.warn('[tgc-patch][http2] fallback to HTTP/1.1 for ' + origin);
        try { if (h2Req && !h2Req.destroyed) h2Req.destroy(); } catch (_) {}
        turboStats.h1 += 1;
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError, true);
    };
    try {
        const h2Headers = Object.assign(
            { ':path': parsed.path || '/', ':method': 'GET' },
            turboFilterReqHeaders(reqHeaders, false, false, false)
        );
        h2Req = sess.request(h2Headers);
    } catch (_) {
        fallback();
        return;
    }
    timer = setTimeout(fallback, 10000);
    if (timer.unref) timer.unref();

    h2Req.on('response', (headers) => {
        if (responded || fellBack) {
            try { h2Req.destroy(); } catch (_) {}
            return;
        }
        responded = true;
        turboStats.h2 += 1;
        if (timer) { clearTimeout(timer); timer = null; }
        const statusCode = headers[':status'] || 200;
        let endedClean = false;
        let aborted = false;
        h2Req.on('aborted', () => { aborted = true; });
        h2Req.on('end', () => { endedClean = true; });
        onResponse(statusCode, turboCopyRespHeaders(headers), h2Req, () => endedClean && !aborted);
    });
    h2Req.on('error', fallback);
    h2Req.on('close', () => {
        if (!responded && !fellBack) fallback();
    });
    h2Req.end();
}

function turboFinishInFlight(file, ok) {
    const waiters = turboInFlight.get(file);
    turboInFlight.delete(file);
    if (!waiters) return;
    for (let i = 0; i < waiters.length; i++) {
        try { waiters[i](ok); } catch (_) {}
    }
}

function turboEnqueueRevalidate(entry, urlStr) {
    if (!entry || turboRevalActive.has(entry.file)) return;
    const meta = turboMeta[entry.rel];
    if (meta && meta.c && Date.now() - meta.c < entry.swrMs) return;
    turboRevalActive.add(entry.file);
    turboStats.swrQueued += 1;
    turboRevalQueue.push({ entry: entry, urlStr: urlStr });
    turboPumpRevalQueue();
}

function turboPumpRevalQueue() {
    while (turboRevalQueue.length > 0 && turboRevalRunning < TURBO_MAX_BG_REVAL) {
        const job = turboRevalQueue.shift();
        turboRevalRunning += 1;
        turboRunBackgroundHead(job.entry, job.urlStr);
    }
}

function turboFinishReval(file) {
    turboRevalActive.delete(file);
    if (turboRevalRunning > 0) turboRevalRunning -= 1;
    turboPumpRevalQueue();
}

function turboRunBackgroundHead(entry, urlStr) {
    const prev = turboMeta[entry.rel] || {};
    const parsed = URL.parse(urlStr);
    const req = https.request({
        hostname: parsed.hostname,
        port: parsed.port,
        path: parsed.path,
        method: 'HEAD',
        agent: turboHttpsAgent,
        timeout: 8000,
        headers: { 'accept-encoding': 'identity' }
    }, (resp) => {
        resp.resume();
        const remoteEtag = resp.headers['etag'] || '';
        const remoteMod = resp.headers['last-modified'] || '';
        const remoteLen = parseInt(resp.headers['content-length'] || '0', 10) || 0;
        const localSize = (turboCacheIndex && turboCacheIndex.get(entry.file)) || 0;

        let changed = false;
        if (resp.statusCode === 200) {
            if (remoteEtag && prev.e) {
                changed = remoteEtag !== prev.e;
            } else if (remoteMod && prev.m) {
                changed = remoteMod !== prev.m;
            } else if (remoteLen > 0 && localSize > 0) {
                changed = remoteLen !== localSize;
            }
        }

        if (!changed) {
            turboUpdateMeta(entry, resp.headers, localSize);
            turboFinishReval(entry.file);
            return;
        }

        // Changed on CDN -> quietly download updated file atomically in background.
        turboFetchHttps(urlStr, { 'accept-encoding': 'identity' }, (code, headers, body, isClean) => {
            if (code !== 200 || headers['content-encoding']) {
                body.resume();
                turboFinishReval(entry.file);
                return;
            }
            const expectedLen = parseInt(headers['content-length'] || '0', 10) || 0;
            let tmpFile = null;
            let ws = null;
            let written = 0;
            try {
                fs.mkdirSync(path.dirname(entry.file), { recursive: true });
                turboTmpSeq += 1;
                tmpFile = entry.file + '.tmp.' + process.pid + '.' + turboTmpSeq;
                ws = fs.createWriteStream(tmpFile);
                ws.on('error', () => { ws = null; });
            } catch (_) {
                body.resume();
                turboFinishReval(entry.file);
                return;
            }
            body.on('data', (chunk) => {
                if (ws) {
                    written += chunk.length;
                    ws.write(chunk);
                }
            });
            body.on('end', () => {
                if (!ws) {
                    try { fs.unlinkSync(tmpFile); } catch (_) {}
                    turboFinishReval(entry.file);
                    return;
                }
                const ok = isClean() && written > 0 && (expectedLen === 0 || written === expectedLen);
                ws.end(() => {
                    if (ok) {
                        try {
                            fs.renameSync(tmpFile, entry.file);
                            turboRamDrop(entry.file);
                            turboLiteDroneCache.delete(entry.file);
                            turboTimerFixCacheDrop(entry.file);
                            if (localSize > 0) {
                                if (turboIsVipDroneEntry(entry)) {
                                    turboPatchedDropFile(turboPatchedPath(entry.rel, localSize, turboPatchedSig('drone')));
                                } else if (turboIsAvatarCacheCandidate(entry)) {
                                    turboPatchedDropFile(turboPatchedPath(entry.rel, localSize, turboPatchedSig('pnz')));
                                } else if (turboIsTimerFixCandidate(entry)) {
                                    turboPatchedDropFile(turboPatchedPath(entry.rel, localSize, turboPatchedSig('swf', turboIsRootStripCandidate(entry))));
                                }
                            }
                            if (turboCacheIndex) turboCacheIndex.set(entry.file, written);
                            turboUpdateMeta(entry, headers, written);
                            turboStats.swrUpdated += 1;
                            log.info('[tgc-patch][swr] updated ' + entry.rel + ' (' + written + ' B)');
                        } catch (_) {
                            try { fs.unlinkSync(tmpFile); } catch (__) {}
                        }
                    } else {
                        try { fs.unlinkSync(tmpFile); } catch (_) {}
                    }
                    turboFinishReval(entry.file);
                });
            });
            body.on('error', () => {
                if (ws) { try { ws.destroy(); } catch (_) {} }
                try { fs.unlinkSync(tmpFile); } catch (_) {}
                turboFinishReval(entry.file);
            });
        }, () => {
            turboFinishReval(entry.file);
        });
    });
    req.on('timeout', () => {
        try { req.destroy(); } catch (_) {}
    });
    req.on('error', () => {
        turboFinishReval(entry.file);
    });
    req.end();
}

function turboStreamAndCache(entry, urlStr, reqHeaders, callback, fallbackSize) {
    const safeCb = turboMakeOnceCallback(callback);
    turboStats.net += 1;
    turboInFlight.set(entry.file, []);
    const cleanHeaders = turboFilterReqHeaders(reqHeaders, false, true, true);
    if (entry.tier === 'revalidate' && fallbackSize > 0) {
        const prev = turboMeta[entry.rel];
        if (prev && prev.e) cleanHeaders['if-none-match'] = prev.e;
        if (prev && prev.m) cleanHeaders['if-modified-since'] = prev.m;
    }

    let responded = false;
    turboFetchWithH2Fallback(urlStr, cleanHeaders, entry.h2, (statusCode, respHeaders, body, isClean) => {
        if (statusCode === 304 && fallbackSize > 0) {
            body.resume();
            turboUpdateMeta(entry, respHeaders, fallbackSize);
            turboFinishInFlight(entry.file, true);
            responded = true;
            turboServeFromDisk(entry, fallbackSize, safeCb, urlStr, reqHeaders);
            return;
        }

        const data = new PassThrough();
        let tmpFile = null;
        let fileStream = null;
        let writtenBytes = 0;
        const expectedLen = parseInt(respHeaders['content-length'] || '0', 10) || 0;
        const canCache = statusCode === 200 && !respHeaders['content-encoding'];
        const optimizeDrone = canCache && turboIsVipDroneEntry(entry);
        const fixAvatarCache = canCache && !optimizeDrone && turboIsAvatarCacheCandidate(entry) && (expectedLen === 0 || expectedLen <= 32 * 1024 * 1024);
        const fixTimers = canCache && !optimizeDrone && !fixAvatarCache && turboIsTimerFixCandidate(entry) && (expectedLen === 0 || expectedLen <= 24 * 1024 * 1024);
        const transformMode = optimizeDrone ? 'drone' : (fixAvatarCache ? 'avatar-cache' : (fixTimers ? 'timers' : null));
        const transformChunks = transformMode ? [] : null;

        if (canCache) {
            try {
                fs.mkdirSync(path.dirname(entry.file), { recursive: true });
                turboTmpSeq += 1;
                tmpFile = entry.file + '.tmp.' + process.pid + '.' + turboTmpSeq;
                fileStream = fs.createWriteStream(tmpFile);
                fileStream.on('error', () => {
                    fileStream = null;
                });
            } catch (_) {
                tmpFile = null;
                fileStream = null;
            }
        }

        if (transformMode) {
            body.on('data', (chunk) => {
                transformChunks.push(chunk);
                if (fileStream) {
                    writtenBytes += chunk.length;
                    fileStream.write(chunk);
                }
            });
            body.on('end', () => {
                const rawBuf = Buffer.concat(transformChunks);
                const ok = isClean() && rawBuf.length > 0 && (expectedLen === 0 || rawBuf.length === expectedLen);
                const sendBuf = () => {
                    const deliver = (finalBuf) => {
                        responded = true;
                        const mem = new PassThrough();
                        mem.end(finalBuf);
                        safeCb({
                            statusCode: statusCode,
                            headers: turboSetContentLengthHeader(respHeaders, finalBuf.length),
                            data: mem
                        });
                    };
                    if (!ok) {
                        deliver(rawBuf);
                        return;
                    }
                    const t0 = Date.now();
                    if (transformMode === 'drone') {
                        turboOptimizeVipDroneSwfAsync(rawBuf, (optBuf) => {
                            if (optBuf) {
                                turboLiteDroneCache.set(entry.file, { origSize: rawBuf.length, buf: optBuf });
                                turboPatchedWriteAsync(turboPatchedPath(entry.rel, rawBuf.length, turboPatchedSig('drone')), optBuf);
                                turboStats.liteDroneHits += 1;
                                log.info(
                                    '[tgc-patch][lite-drones] ' + entry.rel + ' ' +
                                    Math.round(rawBuf.length / 1024) + ' KB -> ' +
                                    Math.round(optBuf.length / 1024) + ' KB (' + (Date.now() - t0) + ' ms)'
                                );
                                deliver(optBuf);
                            } else {
                                log.warn('[tgc-patch][lite-drones] optimization failed for ' + entry.rel + ', serving original');
                                deliver(rawBuf);
                            }
                        });
                        return;
                    }
                    if (transformMode === 'avatar-cache') {
                        turboFixAvatarCacheAsync(rawBuf, (res) => {
                            if (res) {
                                if (res.newLimit > 0) turboStats.avatarCacheHits += 1;
                                if (res.waterRipple > 0) turboStats.waterRippleHits += 1;
                                if (res.mutedNotifs > 0) turboStats.notifsMuted += res.mutedNotifs;
                                if (res.editableTransfer > 0) turboStats.editableTransferHits += 1;
                                turboPatchedWriteAsync(turboPatchedPath(entry.rel, rawBuf.length, turboPatchedSig('pnz')), res.buf);
                                log.info(
                                    '[tgc-patch][pnz-city] ' + entry.rel +
                                    (res.newLimit > 0 ? ' maxSkeletons ' + res.origLimit + ' -> ' + res.newLimit : '') +
                                    (res.furnNewLimit > 0 ? ' furnitureCache ' + res.furnOrigLimit + ' -> ' + res.furnNewLimit : '') +
                                    (res.iconNewLimit > 0 ? ' iconCache ' + res.iconOrigLimit + ' -> ' + res.iconNewLimit : '') +
                                    (res.worldGc > 0 ? ' worldGc=1' : '') +
                                    (res.maxLagClamp > 0 ? ' maxLagClamp=1' : '') +
                                    (res.waterRipple > 0 ? ' waterRipple=1' : '') +
                                    (res.mutedNotifs > 0 ? ' mutedNotifs=' + res.mutedNotifs : '') +
                                    (res.editableTransfer > 0 ? ' editableTransfer=1' : '') +
                                    ' (' + (Date.now() - t0) + ' ms)'
                                );
                                turboBridgeTransformSwf(res.buf, entry.rel, deliver);
                            } else {
                                turboBridgeTransformSwf(rawBuf, entry.rel, deliver);
                            }
                        });
                        return;
                    }
                    if (transformMode === 'timers') {
                        const canStripRoot = turboIsRootStripCandidate(entry);
                        const slb = TURBO_STRIP_LAYER_BLEND ? 1 : 0;
                        turboFixSwfTimersAsync(rawBuf, canStripRoot, TURBO_STRIP_LAYER_BLEND, (res) => {
                            const prev = turboMeta[entry.rel] || {};
                            turboMeta[entry.rel] = Object.assign({}, prev, { ts: rawBuf.length, tf: res ? 1 : 0, tv: TURBO_SWF_SANITIZE_VER, slb: slb });
                            turboMarkMetaDirty();
                            if (res) {
                                const hasTimers = res.closures > 0 || res.forks > 0;
                                turboTimerFixCachePut(entry.file, rawBuf.length, res.buf, { hasTimers: hasTimers, rootPlaces: res.rootPlaces });
                                if (TURBO_SWF_DISK_CACHE && rawBuf.length >= TURBO_PATCHED_DISK_MIN_ORIG) {
                                    turboPatchedWriteAsync(turboPatchedPath(entry.rel, rawBuf.length, turboPatchedSig('swf', canStripRoot)), res.buf);
                                }
                                if (hasTimers) turboStats.timerFixHits += 1;
                                if (res.layerBlendsRemoved > 0) turboStats.layerBlendsRemoved += res.layerBlendsRemoved;
                                if (res.rootPlaces > 0 || res.rootFramesCollapsed > 0) {
                                    turboStats.rootStripHits += 1;
                                    turboStats.rootPlacesRemoved += res.rootPlaces;
                                }
                                if (hasTimers || res.rootFramesCollapsed > 0 || res.layerBlendsRemoved > 0) {
                                    log.info(
                                        '[tgc-patch][fix-timers] ' + entry.rel +
                                        ' closures=' + res.closures +
                                        ' forks=' + res.forks +
                                        ' rootPlaces=' + res.rootPlaces +
                                        ' framesCollapsed=' + res.rootFramesCollapsed +
                                        (res.layerBlendsRemoved > 0 ? ' layerBlends=' + res.layerBlendsRemoved : '') +
                                        ' (' + (Date.now() - t0) + ' ms)'
                                    );
                                }
                                deliver(res.buf);
                            } else {
                                deliver(rawBuf);
                            }
                        });
                        return;
                    }
                    deliver(rawBuf);
                };
                if (fileStream && tmpFile) {
                    const finalTmp = tmpFile;
                    fileStream.end(() => {
                        if (ok) {
                            try {
                                fs.renameSync(finalTmp, entry.file);
                                turboRamDrop(entry.file);
                                turboLiteDroneCache.delete(entry.file);
                                turboTimerFixCacheDrop(entry.file);
                                if (turboCacheIndex) turboCacheIndex.set(entry.file, rawBuf.length);
                                if (entry.tier !== 'immutable') {
                                    turboUpdateMeta(entry, respHeaders, rawBuf.length);
                                }
                                sendBuf();
                                turboFinishInFlight(entry.file, true);
                                return;
                            } catch (_) {
                                try { fs.unlinkSync(finalTmp); } catch (__) {}
                            }
                        } else {
                            try { fs.unlinkSync(finalTmp); } catch (_) {}
                        }
                        sendBuf();
                        turboFinishInFlight(entry.file, false);
                    });
                } else {
                    sendBuf();
                    turboFinishInFlight(entry.file, false);
                }
            });
            body.on('error', (err) => {
                if (fileStream && tmpFile) {
                    try { fileStream.destroy(); } catch (_) {}
                    try { fs.unlinkSync(tmpFile); } catch (_) {}
                }
                if (!responded) {
                    responded = true;
                    safeCb({ error: turboNetErrorCode(err) });
                }
                turboFinishInFlight(entry.file, false);
            });
            return;
        }

        body.on('data', (chunk) => {
            if (!data.destroyed) data.push(chunk);
            if (fileStream) {
                writtenBytes += chunk.length;
                fileStream.write(chunk);
            }
        });
        body.on('end', () => {
            if (!data.destroyed) data.push(null);
            if (fileStream && tmpFile) {
                const finalTmp = tmpFile;
                const ok = isClean() && writtenBytes > 0 && (expectedLen === 0 || writtenBytes === expectedLen);
                fileStream.end(() => {
                    if (ok) {
                        try {
                            fs.renameSync(finalTmp, entry.file);
                            turboRamDrop(entry.file);
                            turboLiteDroneCache.delete(entry.file);
                            turboTimerFixCacheDrop(entry.file);
                            if (turboCacheIndex) turboCacheIndex.set(entry.file, writtenBytes);
                            if (entry.tier !== 'immutable') {
                                turboUpdateMeta(entry, respHeaders, writtenBytes);
                            }
                            turboFinishInFlight(entry.file, true);
                            return;
                        } catch (_) {
                            try { fs.unlinkSync(finalTmp); } catch (__) {}
                        }
                    } else {
                        try { fs.unlinkSync(finalTmp); } catch (_) {}
                    }
                    turboFinishInFlight(entry.file, false);
                });
            } else {
                turboFinishInFlight(entry.file, false);
            }
        });
        body.on('error', () => {
            if (!data.destroyed) data.push(null);
            if (fileStream && tmpFile) {
                try { fileStream.destroy(); } catch (_) {}
                try { fs.unlinkSync(tmpFile); } catch (_) {}
            }
            turboFinishInFlight(entry.file, false);
        });

        responded = true;
        safeCb({
            statusCode: statusCode,
            headers: respHeaders,
            data: data
        });
        if (statusCode >= 400) {
            turboStats.errors += 1;
            log.error('GET | ' + urlStr + ' | Error: ' + statusCode);
        }
    }, (err) => {
        turboFinishInFlight(entry.file, false);
        if (responded) return;
        if (fallbackSize > 0) {
            turboServeFromDisk(entry, fallbackSize, safeCb, urlStr, reqHeaders);
            return;
        }
        turboStats.errors += 1;
        safeCb({ error: turboNetErrorCode(err) });
        log.error('GET | ' + urlStr + ' | Error: ' + err.code + ' ' + err.message);
    });
}

