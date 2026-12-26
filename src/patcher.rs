pub struct PatchOptions {
    pub keep_dpi: bool,
    pub keep_wmode: bool,
    pub keep_launcher: bool,
    pub keep_updater: bool,
    pub no_http2: bool,
    pub no_auto_priority: bool,
}

pub const PATCH_MARKER_PREFIX: &str = "TGC_TURBO_PATCH_";
const GPU_MARKER: &str = "/* TGC_TURBO_PATCH_GPU */";
const PROTO_MARKER: &str = "/* TGC_TURBO_PATCH_PROTO */";
const PRIO_MARKER: &str = "/* TGC_TURBO_PATCH_PRIO */";
const IPC_MARKER: &str = "/* TGC_TURBO_PATCH_IPC */";
const UPDATER_MARKER: &str = "/* TGC_TURBO_PATCH_UPDATER */";
const BB_MARKER: &str = "/* TGC_TURBO_PATCH_BB */";
const HTTP_MARKER: &str = "/* TGC_TURBO_PATCH_HTTP */";
const LOGGER_MARKER: &str = "/* TGC_TURBO_PATCH_LOGGER */";

pub fn is_patched_main_js(src: &str) -> bool {
    src.contains(PATCH_MARKER_PREFIX)
}

pub fn patch_main_js(src: &str, opts: &PatchOptions) -> Result<String, String> {
    let mut out = src.to_string();

    // 1) Inject verified Chromium 85 / Electron 10 GPU & performance switches right after ppapi-flash-version.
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

        // Note: Tortuga Game Club ships Chromium 85 (`ignore-gpu-blacklist`, `enable-oop-rasterization`).
        // Global background throttling overrides are intentionally omitted so the hidden launcher
        // window sleeps while the game window stays awake via `backgroundThrottling: false`.
        let snippet = format!(
            "\n    {GPU_MARKER}\n    app.commandLine.appendSwitch('ignore-gpu-blacklist');\n    app.commandLine.appendSwitch('enable-gpu-rasterization');\n    app.commandLine.appendSwitch('enable-oop-rasterization');\n    app.commandLine.appendSwitch('enable-zero-copy');\n    app.commandLine.appendSwitch('disable-features', 'CalculateNativeWinOcclusion');\n    app.commandLine.appendSwitch('disable-breakpad');\n    app.commandLine.appendSwitch('disable-logging');{dpi_line}"
        );
        out.insert_str(insert_at, &snippet);
    }

    // 2) Replace reimplementProtocols() with Cache Engine v2 + optional auto-priority booster.
    if !out.contains(PROTO_MARKER) {
        let proto_anchor = "function reimplementProtocols()";
        let proto_pos = out
            .find(proto_anchor)
            .ok_or_else(|| "Could not find reimplementProtocols() in main.js".to_string())?;
        out.truncate(proto_pos);

        let h2_flag = if opts.no_http2 { "false" } else { "true" };
        let prio_flag = if opts.no_auto_priority {
            "false"
        } else {
            "true"
        };

        let body = PATCHED_REIMPLEMENT_PROTOCOLS
            .replace("__TURBO_USE_HTTP2__", h2_flag)
            .replace("__TURBO_AUTO_PRIO__", prio_flag);
        out.push_str(&body);
    }

    // Trigger universal auto-priority booster on app ready when enabled.
    if !opts.no_auto_priority && !out.contains(PRIO_MARKER) {
        let ready_anchor = "reimplementProtocols();";
        if let Some(pos) = out.find(ready_anchor) {
            let insert_at = pos + ready_anchor.len();
            let call = format!("\n    {PRIO_MARKER}\n    turboSchedulePriorityBoost();");
            out.insert_str(insert_at, &call);
        }
    }

    Ok(out)
}

pub fn patch_ipc_controller(src: &str, opts: &PatchOptions) -> (String, usize) {
    if src.contains(IPC_MARKER) {
        return (src.to_string(), 0);
    }
    let mut out = src.to_string();
    let mut changes = 0usize;

    // 1) Keep game window awake while letting the launcher window throttle normally.
    let web_prefs_target = "webPreferences: {";
    if let Some(pos) = out.find(web_prefs_target) {
        let insert_at = pos + web_prefs_target.len();
        out.insert_str(
            insert_at,
            "\n                backgroundThrottling: routerUrl === '',\n                spellcheck: false,",
        );
        changes += 1;
    }

    // 2) Only initialize Firebase push receiver in the launcher window (not inside game windows).
    let push_target = "setupPushReceiver(win.webContents);";
    if out.contains(push_target) {
        out = out.replace(
            push_target,
            "if (routerUrl === '') { setupPushReceiver(win.webContents); }",
        );
        changes += 1;
    }

    // 3) Auto-hide the launcher window (stops slick-carousel animations & GPU redraws) while playing.
    if !opts.keep_launcher {
        // Patch `createWindow`'s ready-to-show FIRST (before inserting a second ready-to-show below).
        let launcher_anchor = "win.once('ready-to-show', () => {";
        if let Some(pos) = out.find(launcher_anchor) {
            out.insert_str(
                pos,
                "if (routerUrl === '') { this._launcherWin = win; win.on('closed', () => { if (this._launcherWin === win) this._launcherWin = null; }); }\n        ",
            );
            changes += 1;
        }

        let close_target =
            "win = this.createWindow('app/' + appId + ((fromLink === true) ? '/startFromLink' : ''));";
        if let Some(pos) = out.find(close_target) {
            let end_block_target = "delete this._launchedApps[appId];";
            if let Some(rel_end) = out[pos..].find(end_block_target) {
                let abs_end = pos + rel_end + end_block_target.len();
                let hide_snippet = format!(
                    "{IPC_MARKER}\n            win = this.createWindow('app/' + appId + ((fromLink === true) ? '/startFromLink' : ''));\n            this._launchedApps[appId] = win;\n            win.once('ready-to-show', () => {{\n                if (this._launcherWin && !this._launcherWin.isDestroyed()) {{\n                    this._launcherWin.hide();\n                }}\n            }});\n            win.on('close', (e) => {{\n                delete this._launchedApps[appId];\n                if (Object.keys(this._launchedApps).length === 0 && this._launcherWin && !this._launcherWin.isDestroyed()) {{\n                    this._launcherWin.show();\n                }}\n            }});"
                );
                // Match the full original block including `this._launchedApps[appId] = win; ... });`.
                if let Some(rel_close_end) = out[abs_end..].find("});") {
                    let full_end = abs_end + rel_close_end + 3;
                    out.replace_range(pos..full_end, &hide_snippet);
                    changes += 1;
                }
            }
        }
    }

    // 4) Drop noisy debug/log IPC messages from renderer to main process (keep warn/error).
    let log_anchor = "ipcMain.on(IpcConstants.LOG, (event, level, ...data) => {";
    if let Some(pos) = out.find(log_anchor) {
        let insert_at = pos + log_anchor.len();
        out.insert_str(
            insert_at,
            "\n            if (level === 'debug' || level === 'log') return;",
        );
        changes += 1;
    }

    if changes > 0 && !out.contains(IPC_MARKER) {
        out = format!("{IPC_MARKER}\n{out}");
    }

    (out, changes)
}

pub fn patch_update_handler(src: &str, opts: &PatchOptions) -> (String, bool) {
    if opts.keep_updater || src.contains(UPDATER_MARKER) {
        return (src.to_string(), false);
    }
    let target = "setInterval(() => {\n    autoUpdater.checkForUpdatesAndNotify();\n}, 360000);";
    let target_crlf =
        "setInterval(() => {\r\n    autoUpdater.checkForUpdatesAndNotify();\r\n}, 360000);";

    if src.contains(target) {
        let patched = format!(
            "{UPDATER_MARKER}\n{}",
            src.replace(
                target,
                "// Disabled 6-minute polling (startup check remains enabled)."
            )
        );
        return (patched, true);
    }
    if src.contains(target_crlf) {
        let patched = format!(
            "{UPDATER_MARKER}\n{}",
            src.replace(
                target_crlf,
                "// Disabled 6-minute polling (startup check remains enabled)."
            )
        );
        return (patched, true);
    }
    (src.to_string(), false)
}

pub fn patch_big_brother(src: &str) -> (String, bool) {
    if src.contains(BB_MARKER) {
        return (src.to_string(), false);
    }
    if !src.contains("class BigBrotherController") || !src.contains("new InfluxDB") {
        return (src.to_string(), false);
    }
    let stub = format!(
        r#"{BB_MARKER}
const uuid = require('uuid');
const Storage = require('../Storage');
const Settings = require('../Settings');
const {{getUserLocale}} = require('get-user-locale');

class BigBrotherController {{
    static _instance = null;
    installInfo = {{}};

    static instance() {{
        if (this._instance === null) {{
            this._instance = new BigBrotherController();
        }}
        return this._instance;
    }}

    constructor() {{
        this.installInfo = this.getInstallInfo() || this.generateInstallInfo();
    }}

    writePoint() {{
        // Disabled dead internal InfluxDB endpoint (192.168.3.21:8086).
    }}

    generateInstallInfo() {{
        const info = {{}};
        const date = new Date();
        info.uuid = uuid.v4();
        info.installationTimestamp = Math.floor(date.getTime() / 1000);
        info.language = getUserLocale();
        info.timezone = -(date.getTimezoneOffset() / 60);
        info.clientVersion = Settings.instance().version();
        Storage.instance().saveLocalJson('installInfo.json', info);
        return info;
    }}

    getInstallInfo() {{
        return Storage.instance().getLocalJson('installInfo.json');
    }}
}}

module.exports = BigBrotherController;
"#
    );
    (stub, true)
}

pub fn patch_http_service(src: &str) -> (String, bool) {
    if src.contains(HTTP_MARKER) {
        return (src.to_string(), false);
    }
    if !src.contains("class HttpService") {
        return (src.to_string(), false);
    }
    let patched = format!(
        r#"{HTTP_MARKER}
const https = require("https");
const http = require("http");
const URL = require("url");
const log = require('../Logger');

const turboHttpAgent = new http.Agent({{ keepAlive: true, maxSockets: 8 }});
const turboHttpsAgent = new https.Agent({{ keepAlive: true, maxSockets: 8 }});

class HttpService {{
    static getRequest(url, params) {{
        return new Promise(function (resolve, reject) {{
            const paramsString = HttpService.toPostData(params || {{}});
            const urlInfo = URL.parse(url);
            const isHttps = urlInfo.protocol !== 'http:';
            const client = isHttps ? https : http;
            const sep = urlInfo.path && urlInfo.path.indexOf('?') >= 0 ? '&' : '?';
            const options = {{
                host: urlInfo.hostname,
                port: urlInfo.port,
                path: (urlInfo.path || '/') + (paramsString ? sep + paramsString : ''),
                agent: isHttps ? turboHttpsAgent : turboHttpAgent
            }};

            client.get(options, (resp) => {{
                const chunks = [];
                resp.on('data', (chunk) => chunks.push(chunk));
                resp.on('end', () => resolve(Buffer.concat(chunks)));
            }}).on("error", (err) => {{
                log.info("http request error: " + err.message);
                reject(new Error('Network Error ' + JSON.stringify(err)));
            }});
        }});
    }}

    static postRequest(url, params = {{}}, headers = {{}}) {{
        const paramsString = HttpService.toPostData(params || {{}});
        const allHeaders = {{
            ...headers,
            'content-type': 'application/x-www-form-urlencoded'
        }};
        return HttpService.postData(url, paramsString, allHeaders);
    }}

    static createPostRequest(url, headers = {{}}, callback) {{
        const urlInfo = URL.parse(url);
        const isHttps = urlInfo.protocol === 'https:';
        const client = isHttps ? https : http;
        const options = {{
            host: urlInfo.hostname,
            port: urlInfo.port,
            path: urlInfo.path,
            method: 'POST',
            headers: {{ ...headers }},
            agent: isHttps ? turboHttpsAgent : turboHttpAgent
        }};
        return client.request(options, callback);
    }}

    static postData(url, data = null, headers = {{}}) {{
        return new Promise((resolve, reject) => {{
            const req = HttpService.createPostRequest(url, headers, (resp) => {{
                const chunks = [];
                resp.on('data', (chunk) => chunks.push(chunk));
                resp.on('end', () => resolve(Buffer.concat(chunks)));
            }}).on("error", (err) => {{
                reject(err);
                log.info("http request error: " + err.message);
            }});

            if (data !== null && data !== undefined) {{
                req.write(data);
            }}
            req.end();
        }});
    }}

    static postStreamData(url, stream = null, headers = {{}}) {{
        return new Promise((resolve, reject) => {{
            const req = HttpService.createPostRequest(url, headers, (resp) => {{
                const chunks = [];
                resp.on('data', (chunk) => chunks.push(chunk));
                resp.on('end', () => resolve(Buffer.concat(chunks)));
            }}).on("error", (err) => {{
                reject(err);
                log.info("http request error: " + err.message);
            }});

            stream.pipe(req);
        }});
    }}

    static toPostData(params) {{
        return Object.keys(params).map((k) => encodeURIComponent(k) + "=" + encodeURIComponent(params[k])).join('&');
    }}
}}

module.exports = HttpService;
"#
    );
    (patched, true)
}

pub fn patch_logger(src: &str) -> (String, bool) {
    if src.contains(LOGGER_MARKER) {
        return (src.to_string(), false);
    }
    if !src.contains("class Logger") || !src.contains("electronLogger") {
        return (src.to_string(), false);
    }
    let patched = format!(
        r#"{LOGGER_MARKER}
const electronLogger = require('electron-log');
const isDev = require('electron-is-dev');

electronLogger.transports.ipc.level = false;
electronLogger.transports.file.level = 'info';
electronLogger.transports.file.maxSize = 100 * 1024;
if (!isDev) {{
    electronLogger.transports.file.file = 'system.log';
}}

function redactStr(s) {{
    return s
        .replace(/(access_token|refresh_token|auth_token|session_secret_key|sig)=[^&\s"']+/gi, '$1=[REDACTED]')
        .replace(/("(?:accessToken|refreshToken|authToken|sessionSecretKey|deviceId)"\s*:\s*")[^"]+"/gi, '$1[REDACTED]"')
        .replace(/\bvk2\.a\.[A-Za-z0-9._-]+/g, '[REDACTED_VK_TOKEN]')
        .replace(/\beyJ[A-Za-z0-9_-]{{10,}}\.eyJ[A-Za-z0-9_-]{{10,}}\.[A-Za-z0-9_-]{{10,}}/g, '[REDACTED_JWT]');
}}

function redactArg(a) {{
    if (typeof a === 'string') return redactStr(a);
    if (a && typeof a === 'object' && !(a instanceof Error)) {{
        try {{
            return JSON.parse(redactStr(JSON.stringify(a)));
        }} catch (_) {{
            return a;
        }}
    }}
    return a;
}}

function redactAll(args) {{
    return args.map(redactArg);
}}

class Logger {{
    silly(...args) {{ electronLogger.silly(...redactAll(args)); }}
    debug(...args) {{ electronLogger.debug(...redactAll(args)); }}
    info(...args) {{ electronLogger.info(...redactAll(args)); }}
    log(...args) {{ electronLogger.log(...redactAll(args)); }}
    warn(...args) {{ electronLogger.warn(...redactAll(args)); }}
    error(...args) {{ electronLogger.error(...redactAll(args)); }}
    getLogFileName() {{ return electronLogger.transports.file.file; }}
}}

module.exports = new Logger();
"#
    );
    (patched, true)
}

pub struct RendererPatchStats {
    pub wmode_hits: usize,
    pub log_muted: bool,
    pub self_profile_cached: bool,
    pub friends_cached: bool,
}

pub fn patch_renderer_bundle(src: &str, opts: &PatchOptions) -> (String, RendererPatchStats) {
    let mut out = src.to_string();
    let mut stats = RendererPatchStats {
        wmode_hits: 0,
        log_muted: false,
        self_profile_cached: false,
        friends_cached: false,
    };

    // 1) Hardware Flash output: wmode -> direct
    if !opts.keep_wmode {
        let n1 = out.matches("wmode:\"transparent\"").count();
        if n1 > 0 {
            out = out.replace("wmode:\"transparent\"", "wmode:\"direct\"");
            stats.wmode_hits += n1;
        }
        let n2 = out.matches("wmode: \"transparent\"").count();
        if n2 > 0 {
            out = out.replace("wmode: \"transparent\"", "wmode: \"direct\"");
            stats.wmode_hits += n2;
        }
    }

    // 2) Silence low-level Flash TGC.log() calls (saves IPC + disk writes; keep warn/error).
    let log_es2015 = "logFromFlash(t,e){t<2?console.log(e):t<3?console.warn(e):console.error(e)}";
    if out.contains(log_es2015) {
        out = out.replace(
            log_es2015,
            "logFromFlash(t,e){t<2?0:t<3?console.warn(e):console.error(e)}",
        );
        stats.log_muted = true;
    }

    // 3) Avoid redundant blocking VK users.get HTTP call for the player's own profile at startup.
    let self_es2015 = "getUserProfiles(t){return this.ensureValidToken().then(()=>this.getUserProfilesData(t)).then(t=>this.parseUserProfiles(t))";
    if out.contains(self_es2015) {
        out = out.replace(
            self_es2015,
            "getUserProfiles(t){if(t&&1===t.length){const e=this.createSelfProfile(t);if(e)return Promise.resolve([e])}return this.ensureValidToken().then(()=>this.getUserProfilesData(t)).then(t=>this.parseUserProfiles(t))",
        );
        stats.self_profile_cached = true;
    }
    let self_es5 = "key:\"getUserProfiles\",value:function(t){var e=this;return this.ensureValidToken().then((function(){return e.getUserProfilesData(t)})).then((function(t){return e.parseUserProfiles(t)}))";
    if out.contains(self_es5) {
        out = out.replace(
            self_es5,
            "key:\"getUserProfiles\",value:function(t){var e=this;if(t&&1===t.length){var n=this.createSelfProfile(t);if(n)return Promise.resolve([n])}return this.ensureValidToken().then((function(){return e.getUserProfilesData(t)})).then((function(t){return e.parseUserProfiles(t)}))",
        );
        stats.self_profile_cached = true;
    }

    // 4) Cache getFriendProfiles() in memory for 2 minutes.
    let fr_es2015 = "getFriendProfiles(){return this.ensureValidToken().then(()=>this.getFriendProfilesData()).then(t=>this.parseUserProfiles(t.items))}";
    if out.contains(fr_es2015) {
        out = out.replace(
            fr_es2015,
            "getFriendProfiles(){if(this._tgcFr&&Date.now()-this._tgcFrTs<12e4)return Promise.resolve(this._tgcFr);return this.ensureValidToken().then(()=>this.getFriendProfilesData()).then(t=>{const e=this.parseUserProfiles(t.items);return this._tgcFr=e,this._tgcFrTs=Date.now(),e})}",
        );
        stats.friends_cached = true;
    }
    let fr_es5 = "key:\"getFriendProfiles\",value:function(){var t=this;return this.ensureValidToken().then((function(){return t.getFriendProfilesData()})).then((function(e){return t.parseUserProfiles(e.items)}))}";
    if out.contains(fr_es5) {
        out = out.replace(
            fr_es5,
            "key:\"getFriendProfiles\",value:function(){var t=this;if(this._tgcFr&&Date.now()-this._tgcFrTs<12e4)return Promise.resolve(this._tgcFr);return this.ensureValidToken().then((function(){return t.getFriendProfilesData()})).then((function(e){var n=t.parseUserProfiles(e.items);return t._tgcFr=n,t._tgcFrTs=Date.now(),n}))}",
        );
        stats.friends_cached = true;
    }

    (out, stats)
}

/// Removes `<script ... nomodule ...></script>` tags pointing at pruned ES5 bundles in `--slim` mode.
pub fn patch_index_html_slim(src: &str) -> (String, usize) {
    let mut out = src.to_string();
    let mut removed = 0usize;
    while let Some(pos) = out.find("<script ") {
        let Some(end_rel) = out[pos..].find("</script>") else {
            break;
        };
        let end = pos + end_rel + "</script>".len();
        let tag = &out[pos..end];
        if tag.contains(" nomodule") && tag.contains("-es5.") {
            out.replace_range(pos..end, "");
            removed += 1;
        } else {
            // Advance past non-matching script tags safely.
            let tail = out[end..].to_string();
            let head = out[..end].to_string();
            let (rest, n) = patch_index_html_slim(&tail);
            return (format!("{head}{rest}"), removed + n);
        }
    }
    (out, removed)
}

const PATCHED_REIMPLEMENT_PROTOCOLS: &str = r#"/* TGC_TURBO_PATCH_PROTO */
const turboOs = require('os');
if (!process.env.UV_THREADPOOL_SIZE) {
    process.env.UV_THREADPOOL_SIZE = '16';
}
let turboHttp2 = null;
try {
    turboHttp2 = require('http2');
} catch (_) {}

const TURBO_USE_HTTP2 = __TURBO_USE_HTTP2__;
const TURBO_AUTO_PRIO = __TURBO_AUTO_PRIO__;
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
const TURBO_RAM_MAX_TOTAL = 48 * 1024 * 1024;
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

const turboHttpsAgent = new https.Agent({ keepAlive: true, maxSockets: 16 });
const turboH2Sessions = new Map();
const turboInFlight = new Map();
const turboRevalActive = new Set();
const turboRevalQueue = [];
let turboRevalRunning = 0;
const turboBoostedPids = new Set();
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
                walk(full);
            } else if (ent.isFile()) {
                if (ent.name === '_meta.json' || ent.name.indexOf('.tmp.') >= 0) continue;
                try {
                    const st = fs.statSync(full);
                    if (st.size > 0) {
                        turboCacheIndex.set(full, st.size);
                    }
                } catch (_) {}
            }
        }
    }
    walk(root);

    if (!turboCleanupScheduled) {
        turboCleanupScheduled = true;
        const t = setTimeout(turboMaintenanceCleanup, 15000);
        if (t.unref) t.unref();
        app.on('before-quit', turboFlushMetaSync);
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
                walk(full);
            } else if (ent.isFile()) {
                if (ent.name.indexOf('.tmp.') >= 0) {
                    try { fs.unlinkSync(full); } catch (_) {}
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
            try { fs.unlinkSync(oldFile); } catch (_) {}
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
            try { fs.unlinkSync(oldFile); } catch (_) {}
            if (turboCacheIndex) turboCacheIndex.delete(oldFile);
            const rel = path.relative(root, oldFile).replace(/\\/g, '/');
            if (turboMeta[rel]) {
                delete turboMeta[rel];
                turboMarkMetaDirty();
            }
        }
    });
}

function turboSchedulePriorityBoost() {
    if (!TURBO_AUTO_PRIO || !turboOs || !turboOs.setPriority || !turboOs.constants || !turboOs.constants.priority) {
        return;
    }
    const PRIO_HIGH = turboOs.constants.priority.PRIORITY_HIGH;
    const PRIO_ABOVE = turboOs.constants.priority.PRIORITY_ABOVE_NORMAL;

    function boostNow() {
        try {
            const metrics = app.getAppMetrics();
            for (let i = 0; i < metrics.length; i++) {
                const m = metrics[i];
                if (!m || !m.pid || turboBoostedPids.has(m.pid)) continue;
                if (m.type === 'Pepper Plugin') {
                    try {
                        turboOs.setPriority(m.pid, PRIO_HIGH);
                        turboBoostedPids.add(m.pid);
                    } catch (_) {
                        turboBoostedPids.add(m.pid);
                    }
                } else if (m.type === 'GPU') {
                    try {
                        turboOs.setPriority(m.pid, PRIO_ABOVE);
                        turboBoostedPids.add(m.pid);
                    } catch (_) {
                        turboBoostedPids.add(m.pid);
                    }
                }
            }
        } catch (_) {}
    }

    boostNow();
    [3000, 8000, 15000].forEach((ms) => {
        const t = setTimeout(boostNow, ms);
        if (t.unref) t.unref();
    });
    const iv = setInterval(boostNow, 20000);
    if (iv.unref) iv.unref();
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

function turboFilterReqHeaders(srcHeaders, forH2, forceIdentity) {
    const out = {};
    if (srcHeaders && typeof srcHeaders === 'object') {
        const keys = Object.keys(srcHeaders);
        for (let i = 0; i < keys.length; i++) {
            const k = keys[i];
            const lk = k.toLowerCase();
            if (lk.startsWith(':')) continue;
            if (forH2 && (lk === 'host' || lk === 'connection' || lk === 'keep-alive' || lk === 'proxy-connection' || lk === 'transfer-encoding' || lk === 'upgrade')) {
                continue;
            }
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
        if (!k.startsWith(':')) {
            out[k] = headers[k];
        }
    }
    return out;
}

function turboServeFromDisk(entry, size, callback) {
    const hdrs = {
        'content-type': turboMimeFor(entry.file),
        'content-length': String(size),
        'access-control-allow-origin': '*'
    };
    const hot = turboRam.get(entry.file);
    if (hot && hot.length === size) {
        turboRam.delete(entry.file);
        turboRam.set(entry.file, hot);
        const mem = new PassThrough();
        mem.end(hot);
        callback({ statusCode: 200, headers: hdrs, data: mem });
        return;
    }
    if (size > 0 && size <= TURBO_RAM_MAX_FILE) {
        fs.readFile(entry.file, (err, buf) => {
            if (err || buf.length !== size) {
                if (turboCacheIndex) turboCacheIndex.delete(entry.file);
                callback({ error: -6 });
                return;
            }
            turboRamPut(entry.file, buf);
            const mem = new PassThrough();
            mem.end(buf);
            callback({ statusCode: 200, headers: hdrs, data: mem });
        });
        return;
    }
    const stream = fs.createReadStream(entry.file, { highWaterMark: turboHwmFor(size) });
    stream.on('error', () => {
        if (turboCacheIndex) turboCacheIndex.delete(entry.file);
    });
    callback({
        statusCode: 200,
        headers: {
            'content-type': turboMimeFor(entry.file),
            'content-length': String(size),
            'access-control-allow-origin': '*'
        },
        data: stream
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
    if (!TURBO_USE_HTTP2 || !turboHttp2) return null;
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
        sess.on('error', drop);
        sess.on('close', drop);
        sess.on('goaway', drop);
        turboH2Sessions.set(origin, sess);
        return sess;
    } catch (_) {
        return null;
    }
}

function turboFetchHttps(urlStr, reqHeaders, onResponse, onError) {
    const parsed = URL.parse(urlStr);
    const opts = {
        protocol: parsed.protocol,
        hostname: parsed.hostname,
        port: parsed.port,
        path: parsed.path,
        method: 'GET',
        headers: reqHeaders,
        agent: turboHttpsAgent
    };
    const req = https.request(opts, (resp) => {
        onResponse(resp.statusCode, turboCopyRespHeaders(resp.headers), resp, () => resp.complete);
    });
    req.on('error', onError);
    req.end();
}

function turboFetchWithH2Fallback(urlStr, reqHeaders, useH2, onResponse, onError) {
    if (!useH2 || !TURBO_USE_HTTP2 || !turboHttp2) {
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError);
        return;
    }
    const parsed = URL.parse(urlStr);
    const origin = parsed.protocol + '//' + parsed.host;
    const sess = turboGetH2Session(origin);
    if (!sess) {
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError);
        return;
    }
    let responded = false;
    let fellBack = false;
    let h2Req;
    try {
        const h2Headers = Object.assign(
            { ':path': parsed.path || '/', ':method': 'GET' },
            turboFilterReqHeaders(reqHeaders, true, false)
        );
        h2Req = sess.request(h2Headers);
    } catch (_) {
        turboFetchHttps(urlStr, reqHeaders, onResponse, onError);
        return;
    }

    h2Req.on('response', (headers) => {
        responded = true;
        const statusCode = headers[':status'] || 200;
        let endedClean = false;
        let aborted = false;
        h2Req.on('aborted', () => { aborted = true; });
        h2Req.on('end', () => { endedClean = true; });
        onResponse(statusCode, turboCopyRespHeaders(headers), h2Req, () => endedClean && !aborted);
    });
    h2Req.on('error', (err) => {
        if (!responded && !fellBack) {
            fellBack = true;
            turboFetchHttps(urlStr, reqHeaders, onResponse, onError);
        } else if (!responded) {
            onError(err);
        }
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
                            if (turboCacheIndex) turboCacheIndex.set(entry.file, written);
                            turboUpdateMeta(entry, headers, written);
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
    turboInFlight.set(entry.file, []);
    const cleanHeaders = turboFilterReqHeaders(reqHeaders, false, true);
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
            turboServeFromDisk(entry, fallbackSize, callback);
            return;
        }

        const data = new PassThrough();
        let tmpFile = null;
        let fileStream = null;
        let writtenBytes = 0;
        const expectedLen = parseInt(respHeaders['content-length'] || '0', 10) || 0;
        const canCache = statusCode === 200 && !respHeaders['content-encoding'];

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

        body.on('data', (chunk) => {
            data.push(chunk);
            if (fileStream) {
                writtenBytes += chunk.length;
                fileStream.write(chunk);
            }
        });
        body.on('end', () => {
            data.push(null);
            if (fileStream && tmpFile) {
                const finalTmp = tmpFile;
                const ok = isClean() && writtenBytes > 0 && (expectedLen === 0 || writtenBytes === expectedLen);
                fileStream.end(() => {
                    if (ok) {
                        try {
                            fs.renameSync(finalTmp, entry.file);
                            turboRamDrop(entry.file);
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
            data.push(null);
            if (fileStream && tmpFile) {
                try { fileStream.destroy(); } catch (_) {}
                try { fs.unlinkSync(tmpFile); } catch (_) {}
            }
            turboFinishInFlight(entry.file, false);
        });

        responded = true;
        callback({
            statusCode: statusCode,
            headers: respHeaders,
            data: data
        });
        if (statusCode >= 400) {
            log.error('GET | ' + urlStr + ' | Error: ' + statusCode);
        }
    }, (err) => {
        turboFinishInFlight(entry.file, false);
        if (responded) return;
        if (fallbackSize > 0) {
            turboServeFromDisk(entry, fallbackSize, callback);
            return;
        }
        callback({ error: err.code || -2 });
        log.error('GET | ' + urlStr + ' | Error: ' + err.code + ' ' + err.message);
    });
}

function reimplementProtocols() {
    const cacheIndex = turboEnsureIndex();

    protocol.interceptStreamProtocol('https', (request, callback) => {
        if (request.url.startsWith('https://tgc.el/closeBillingWindow')) {
            IpcController.instance().closeBillingWindow();
            return;
        }

        if (!request.url.startsWith('https://tgc.el/')) {
            if (request.method === 'GET') {
                if (TURBO_DEAD_URLS.has(request.url.split('?')[0])) {
                    const empty = new PassThrough();
                    empty.end();
                    callback({ statusCode: 404, headers: { 'content-length': '0' }, data: empty });
                    return;
                }

                const entry = turboClassifyCache(request.url);
                if (entry) {
                    const cachedSize = cacheIndex.get(entry.file) || 0;
                    if (cachedSize > 0 && entry.tier === 'immutable') {
                        turboServeFromDisk(entry, cachedSize, callback);
                        return;
                    }
                    if (cachedSize > 0 && entry.tier === 'swr') {
                        turboServeFromDisk(entry, cachedSize, callback);
                        turboEnqueueRevalidate(entry, request.url);
                        return;
                    }
                    if (turboInFlight.has(entry.file)) {
                        turboInFlight.get(entry.file).push((ok) => {
                            const sz = ok ? (cacheIndex.get(entry.file) || 0) : 0;
                            if (sz > 0) {
                                turboServeFromDisk(entry, sz, callback);
                            } else {
                                const fwdHeaders = turboFilterReqHeaders(request.headers, false, false);
                                turboFetchHttps(request.url, fwdHeaders, (code, headers, body) => {
                                    callback({ statusCode: code, headers: headers, data: body });
                                }, (err) => callback({ error: err.code || -2 }));
                            }
                        });
                        return;
                    }
                    turboStreamAndCache(entry, request.url, request.headers, callback, cachedSize);
                    return;
                }

                // Non-cached GET: preserve request headers and reuse keep-alive agent.
                const fwdHeaders = turboFilterReqHeaders(request.headers, false, false);
                turboFetchHttps(request.url, fwdHeaders, (statusCode, respHeaders, body) => {
                    callback({
                        statusCode: statusCode,
                        headers: respHeaders,
                        data: body
                    });
                    if (statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + statusCode);
                    }
                }, (err) => {
                    callback({ error: err.code || -2 });
                    log.error(request.method + ' | ' + request.url + ' | Error: ' + err.code + ' ' + err.message);
                });
            } else {
                const urlInfo = URL.parse(request.url);
                const fwdHeaders = turboFilterReqHeaders(request.headers, false, false);
                const options = {
                    host: urlInfo.hostname,
                    port: urlInfo.port,
                    path: urlInfo.path,
                    method: request.method || 'POST',
                    headers: fwdHeaders,
                    agent: turboHttpsAgent
                };
                const req = https.request(options, (resp) => {
                    callback({
                        statusCode: resp.statusCode,
                        headers: turboCopyRespHeaders(resp.headers),
                        data: resp
                    });
                    if (resp.statusCode >= 400) {
                        log.error(request.method + ' | ' + request.url + ' | Error: ' + resp.statusCode + ' ' + resp.statusMessage);
                    }
                }).on('error', (err) => {
                    callback({ error: err.code || -2 });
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

        callback({
            headers: {
                'Content-Type': mime
            },
            data: fs.createReadStream(__dirname + '/dist/' + url)
        });
    });
}
"#;
