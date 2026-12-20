pub struct PatchOptions {
    pub keep_dpi: bool,
    pub keep_wmode: bool,
}

const GPU_MARKER: &str = "/* TGC_TURBO_PATCH_GPU */";
const PROTO_MARKER: &str = "/* TGC_TURBO_PATCH_PROTO */";

pub fn patch_main_js(src: &str, opts: &PatchOptions) -> Result<String, String> {
    let mut out = src.to_string();

    // 1) Inject Chromium/GPU performance switches right after ppapi-flash-version.
    if !out.contains(GPU_MARKER) {
        let anchor = "app.commandLine.appendSwitch('ppapi-flash-version', version);";
        let pos = out
            .find(anchor)
            .ok_or_else(|| "Could not find ppapi-flash-version anchor in main.js".to_string())?;
        let insert_at = pos + anchor.len();

        let dpi_line = if opts.keep_dpi {
            ""
        } else {
            "\n    app.commandLine.appendSwitch('force-device-scale-factor', '1');"
        };

        let snippet = format!(
            "\n    {GPU_MARKER}\n    app.commandLine.appendSwitch('ignore-gpu-blocklist');\n    app.commandLine.appendSwitch('enable-gpu-rasterization');\n    app.commandLine.appendSwitch('enable-zero-copy');\n    app.commandLine.appendSwitch('enable-accelerated-2d-canvas');\n    app.commandLine.appendSwitch('disable-background-timer-throttling');\n    app.commandLine.appendSwitch('disable-renderer-backgrounding');\n    app.commandLine.appendSwitch('disable-backgrounding-occluded-windows');\n    app.commandLine.appendSwitch('js-flags', '--max-old-space-size=4096');{dpi_line}"
        );
        out.insert_str(insert_at, &snippet);
    }

    // 2) Replace reimplementProtocols() with SSD cache + HTTP keep-alive + quiet logs.
    if !out.contains(PROTO_MARKER) {
        let proto_anchor = "function reimplementProtocols()";
        let proto_pos = out
            .find(proto_anchor)
            .ok_or_else(|| "Could not find reimplementProtocols() in main.js".to_string())?;
        out.truncate(proto_pos);
        out.push_str(PATCHED_REIMPLEMENT_PROTOCOLS);
    }

    Ok(out)
}

pub fn patch_renderer_bundle(src: &str, opts: &PatchOptions) -> (String, usize) {
    if opts.keep_wmode {
        return (src.to_string(), 0);
    }
    let mut count = 0usize;
    let mut out = src.to_string();

    let n1 = out.matches("wmode:\"transparent\"").count();
    if n1 > 0 {
        out = out.replace("wmode:\"transparent\"", "wmode:\"direct\"");
        count += n1;
    }

    let n2 = out.matches("wmode: \"transparent\"").count();
    if n2 > 0 {
        out = out.replace("wmode: \"transparent\"", "wmode: \"direct\"");
        count += n2;
    }

    (out, count)
}

const PATCHED_REIMPLEMENT_PROTOCOLS: &str = r#"/* TGC_TURBO_PATCH_PROTO */
const turboHttpsAgent = new https.Agent({ keepAlive: true, maxSockets: 16 });
let turboTmpSeq = 0;

function turboGetCacheRoot() {
    return path.join(app.getPath('userData'), 'SwfFastCache');
}

function turboMimeFor(filePath) {
    const lower = filePath.toLowerCase();
    if (lower.endsWith('.swf')) return 'application/x-shockwave-flash';
    if (lower.endsWith('.xml')) return 'application/xml; charset=utf-8';
    if (lower.endsWith('.json')) return 'application/json; charset=utf-8';
    if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
    if (lower.endsWith('.png')) return 'image/png';
    if (lower.endsWith('.gif')) return 'image/gif';
    if (lower.endsWith('.mp3')) return 'audio/mpeg';
    return 'application/octet-stream';
}

function turboCachePathFor(urlStr) {
    try {
        const parsed = URL.parse(urlStr);
        if (!parsed || parsed.hostname !== 'cdn-sp.tortugasocial.com') return null;
        const p = parsed.pathname || '';
        const lower = p.toLowerCase();
        if (lower.indexOf('resourceversionstandalone.json') >= 0) return null;
        if (lower.indexOf('crossdomain.xml') >= 0) return null;
        const okExt =
            lower.endsWith('.swf') ||
            lower.endsWith('.jpg') ||
            lower.endsWith('.jpeg') ||
            lower.endsWith('.png') ||
            lower.endsWith('.gif') ||
            lower.endsWith('.mp3') ||
            lower.endsWith('.xml') ||
            lower.endsWith('.json');
        if (!okExt) return null;
        const parts = p.split('/').filter(Boolean);
        for (let i = 0; i < parts.length; i++) {
            if (parts[i] === '..' || parts[i] === '.') return null;
        }
        return path.join(turboGetCacheRoot(), ...parts);
    } catch (e) {
        return null;
    }
}

function reimplementProtocols() {
    protocol.interceptStreamProtocol('https', (request, callback) => {
        if (request.url.startsWith('https://tgc.el/closeBillingWindow')) {
            IpcController.instance().closeBillingWindow();
            return;
        }

        if (!request.url.startsWith('https://tgc.el/')) {
            if (request.method === 'GET') {
                const cacheFile = turboCachePathFor(request.url);
                if (cacheFile) {
                    try {
                        const stat = fs.statSync(cacheFile);
                        if (stat.isFile() && stat.size > 0) {
                            callback({
                                statusCode: 200,
                                headers: {
                                    'content-type': turboMimeFor(cacheFile),
                                    'content-length': String(stat.size),
                                    'access-control-allow-origin': '*'
                                },
                                data: fs.createReadStream(cacheFile)
                            });
                            return;
                        }
                    } catch (_) {}
                }

                https.get(request.url, { agent: turboHttpsAgent }, (resp) => {
                    const data = new PassThrough();
                    let tmpFile = null;
                    let fileStream = null;
                    let writtenBytes = 0;
                    const expectedLen = parseInt(resp.headers['content-length'] || '0', 10) || 0;
                    const canCache = cacheFile && resp.statusCode === 200 && !resp.headers['content-encoding'];
                    if (canCache) {
                        try {
                            fs.mkdirSync(path.dirname(cacheFile), { recursive: true });
                            turboTmpSeq += 1;
                            tmpFile = cacheFile + '.tmp.' + process.pid + '.' + turboTmpSeq;
                            fileStream = fs.createWriteStream(tmpFile);
                            fileStream.on('error', () => {
                                fileStream = null;
                            });
                        } catch (e) {
                            tmpFile = null;
                            fileStream = null;
                        }
                    }

                    resp.on('data', (chunk) => {
                        data.push(chunk);
                        if (fileStream) {
                            writtenBytes += chunk.length;
                            fileStream.write(chunk);
                        }
                    });
                    resp.on('end', () => {
                        data.push(null);
                        if (fileStream && tmpFile) {
                            const finalTmp = tmpFile;
                            const isComplete =
                                resp.complete &&
                                writtenBytes > 0 &&
                                (expectedLen === 0 || writtenBytes === expectedLen);
                            fileStream.end(() => {
                                if (isComplete) {
                                    try {
                                        fs.renameSync(finalTmp, cacheFile);
                                    } catch (e) {
                                        try { fs.unlinkSync(finalTmp); } catch (_) {}
                                    }
                                } else {
                                    try { fs.unlinkSync(finalTmp); } catch (_) {}
                                }
                            });
                        }
                    });
                    resp.on('error', () => {
                        if (fileStream && tmpFile) {
                            try { fileStream.destroy(); } catch (_) {}
                            try { fs.unlinkSync(tmpFile); } catch (_) {}
                        }
                    });

                    callback({
                        statusCode: resp.statusCode,
                        headers: resp.headers,
                        data: data
                    });
                    if (resp.statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + resp.statusCode + ' ' + resp.statusMessage);
                    }
                }).on('error', (err) => {
                    callback({
                        error: err.code
                    });
                    log.error(request.method + ' | ' + request.url + ' | Error: ' + err.code + ' ' + err.message);
                });
            } else {
                const urlInfo = URL.parse(request.url);
                const options = {
                    host: urlInfo.hostname,
                    port: urlInfo.port,
                    path: urlInfo.path,
                    method: request.method || 'POST',
                    headers: request.headers,
                    agent: turboHttpsAgent
                };
                const req = https.request(options, (resp) => {
                    const data = new PassThrough();
                    resp.on('data', (chunk) => {
                        data.push(chunk);
                    });
                    resp.on('end', () => {
                        data.push(null);
                    });
                    callback({
                        statusCode: resp.statusCode,
                        headers: resp.headers,
                        data: data
                    });
                    if (resp.statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + resp.statusCode + ' ' + resp.statusMessage);
                    }
                }).on('error', (err) => {
                    callback({
                        error: err.code
                    });
                    log.error(request.method + ' | ' + request.url + ' | Error: ' + err.code + ' ' + err.message);
                });
                if (request && request.uploadData && request.uploadData.length > 0) {
                    req.write(request.uploadData[0].bytes);
                }
                req.end();
            }
            return;
        }

        let url = request.url.substr(15);

        if (url.indexOf('#') >= 0) {
            url = url.substr(0, url.indexOf('#'));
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

        callback({
            headers: {
                'Content-Type': mime
            },
            data: fs.createReadStream(__dirname + '/dist/' + url)
        });
    });
}
"#;
