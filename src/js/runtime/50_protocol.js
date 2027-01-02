function reimplementProtocols() {
    const dpiVal = app.commandLine.hasSwitch('force-device-scale-factor')
        ? app.commandLine.getSwitchValue('force-device-scale-factor')
        : 'native';
    log.info(
        '[tgc-patch] Active: gpuFlags=' + (process.platform === 'darwin' ? 'macos-safe' : 'win-perf') +
        ', wmode=' + (TURBO_WMODE_OPAQUE ? 'opaque' : 'transparent') +
        ', http2=' + TURBO_USE_HTTP2 +
        ', autoPrio=' + TURBO_AUTO_PRIO +
        ', liteDrones=' + TURBO_LITE_DRONES +
        ', fixSwfTimers=' + TURBO_FIX_SWF_TIMERS +
        ', muteNotifs=' + Array.from(TURBO_MUTE_NOTIFS).join(',') +
        ', dpi=' + dpiVal +
        ', vkFriendsToken=' + TURBO_VK_FRIENDS_TOKEN +
        ', bridge=' + TURBO_BRIDGE +
        ', swfDiskCache=' + TURBO_SWF_DISK_CACHE +
        ', stripLayerBlend=' + TURBO_STRIP_LAYER_BLEND +
        ', noWaterRipple=' + TURBO_ABC_NO_WATER_RIPPLE +
        ', threadpool=' + (process.env.UV_THREADPOOL_SIZE || 'default')
    );
    const cacheIndex = turboEnsureIndex();

    protocol.interceptStreamProtocol('https', (request, callback) => {
        const safeCb = turboMakeOnceCallback(callback);
        if (turboBridgeIsProxyUrl(request.url)) {
            turboBridgeProxy(request, safeCb);
            return;
        }
        if (request.url.startsWith('https://tgc.el/closeBillingWindow')) {
            IpcController.instance().closeBillingWindow();
            return;
        }

        if (!request.url.startsWith('https://tgc.el/')) {
            if (request.method === 'GET') {
                if (TURBO_DEAD_URLS.has(request.url.split('?')[0])) {
                    turboStats.dead404 += 1;
                    const empty = new PassThrough();
                    empty.end();
                    safeCb({ statusCode: 404, headers: { 'content-length': '0' }, data: empty });
                    return;
                }

                const hasRange = request.headers && (request.headers['range'] || request.headers['Range']);
                const entry = hasRange ? null : turboClassifyCache(request.url);
                if (entry) {
                    const cachedSize = cacheIndex.get(entry.file) || 0;
                    if (cachedSize > 0 && entry.tier === 'immutable') {
                        turboServeFromDisk(entry, cachedSize, safeCb, request.url, request.headers);
                        return;
                    }
                    if (cachedSize > 0 && entry.tier === 'swr') {
                        turboServeFromDisk(entry, cachedSize, safeCb, request.url, request.headers);
                        turboEnqueueRevalidate(entry, request.url);
                        return;
                    }
                    if (turboInFlight.has(entry.file)) {
                        turboStats.dedup += 1;
                        turboInFlight.get(entry.file).push((ok) => {
                            const sz = ok ? (cacheIndex.get(entry.file) || 0) : 0;
                            if (sz > 0) {
                                turboServeFromDisk(entry, sz, safeCb, request.url, request.headers);
                            } else {
                                const fwdHeaders = turboFilterReqHeaders(request.headers, false, false, false);
                                turboFetchHttps(request.url, fwdHeaders, (code, headers, body) => {
                                    safeCb({ statusCode: code, headers: headers, data: turboPipeToPassThrough(body) });
                                }, (err) => safeCb({ error: turboNetErrorCode(err) }), true);
                            }
                        });
                        return;
                    }
                    turboStreamAndCache(entry, request.url, request.headers, safeCb, cachedSize);
                    return;
                }

                // Non-cached GET: strip hop-by-hop headers, wrap in PassThrough, retry stale sockets once.
                const fwdHeaders = turboFilterReqHeaders(request.headers, false, false, false);
                turboFetchHttps(request.url, fwdHeaders, (statusCode, respHeaders, body) => {
                    safeCb({
                        statusCode: statusCode,
                        headers: respHeaders,
                        data: turboPipeToPassThrough(body)
                    });
                    if (statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + statusCode);
                    }
                }, (err) => {
                    safeCb({ error: turboNetErrorCode(err) });
                    log.error(request.method + ' | ' + request.url + ' | Error: ' + err.code + ' ' + err.message);
                }, true);
            } else {
                const urlInfo = URL.parse(request.url);
                const fwdHeaders = turboFilterReqHeaders(request.headers, true, false, false);
                const options = {
                    host: urlInfo.hostname,
                    port: urlInfo.port,
                    path: urlInfo.path,
                    method: request.method || 'POST',
                    headers: fwdHeaders
                };
                const req = https.request(options, (resp) => {
                    safeCb({
                        statusCode: resp.statusCode,
                        headers: turboCopyRespHeaders(resp.headers),
                        data: turboPipeToPassThrough(resp)
                    });
                    if (resp.statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + resp.statusCode + ' ' + resp.statusMessage);
                    }
                }).on('error', (err) => {
                    safeCb({ error: turboNetErrorCode(err) });
                    log.error(request.method + ' | ' + request.url + ' | Error: ' + err.code + ' ' + err.message);
                });
                if (request && request.uploadData && request.uploadData.length > 0) {
                    for (let i = 0; i < request.uploadData.length; i++) {
                        const part = request.uploadData[i];
                        if (part && part.bytes) {
                            req.write(part.bytes);
                        }
                    }
                }
                req.end();
            }
            return;
        }

        let url = request.url.substr(15);

        if (url.indexOf('#') >= 0) {
            url = url.substr(0, url.indexOf('#'));
        }
        if (url.indexOf('?') >= 0) {
            url = url.substr(0, url.indexOf('?'));
        }
        if (url === '') {
            url = 'index.html';
        }

        let mime = 'text/html';
        if (url.endsWith('.js')) {
            mime = 'text/javascript';
        } else if (url.endsWith('.css')) {
            mime = 'text/css';
        }

        safeCb({
            headers: {
                'Content-Type': mime
            },
            data: fs.createReadStream(__dirname + '/dist/' + url)
        });
    });
}
