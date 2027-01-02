use super::assets::{decompress_lzss, REIMPLEMENT_PROTOCOLS_LZSS};
use crate::options::{PatchOptions, ALL_NOTIF_CATS};

const GPU_MARKER: &str = "/* TGC_TURBO_PATCH_GPU */";
const PROTO_MARKER: &str = "/* TGC_TURBO_PATCH_PROTO */";
const PRIO_MARKER: &str = "/* TGC_TURBO_PATCH_PRIO */";

/// Dev-only: drop individual Chromium switch lines from the injected GPU snippet.
fn filter_gpu_snippet(snippet: &str, opts: &PatchOptions) -> String {
    const GROUPS: [(&str, &[&str]); 3] = [
        ("breakpad-logging", &["disable-breakpad", "disable-logging"]),
        (
            "gpu-raster",
            &[
                "ignore-gpu-blacklist",
                "enable-gpu-rasterization",
                "enable-oop-rasterization",
                "enable-zero-copy",
            ],
        ),
        ("gpu-occlusion", &["'disable-features'"]),
    ];
    snippet
        .split_inclusive('\n')
        .filter(|line| {
            !GROUPS
                .iter()
                .any(|(id, keys)| opts.dev_skip(id) && keys.iter().any(|k| line.contains(k)))
        })
        .collect()
}

pub fn patch_main_js(src: &str, opts: &PatchOptions) -> Result<String, String> {
    let mut out = src.to_string();

    // 1) Inject verified Chromium 85 / Electron 10 GPU & performance switches right after ppapi-flash-version.
    if !opts.dev_skip("gpu-switches") && !out.contains(GPU_MARKER) {
        let anchor = "app.commandLine.appendSwitch('ppapi-flash-version', version);";
        let pos = out
            .find(anchor)
            .ok_or_else(|| "Could not find ppapi-flash-version anchor in main.js".to_string())?;
        let insert_at = pos + anchor.len();

        let dpi_line = if opts.keep_dpi {
            ""
        } else {
            "\n        app.commandLine.appendSwitch('force-device-scale-factor', '1');"
        };

        // Note: Tortuga Game Club ships Electron 10.1.1 / Chromium 85.0.4183.93.
        // On macOS, avoid overriding Chromium's GPU blocklist, OOP rasterization, zero-copy
        // IOSurface uploads, Windows-only occlusion flags, and forced 1x Retina scaling.
        // Global background throttling overrides are intentionally omitted so the hidden launcher
        // window sleeps while the game window stays awake via `backgroundThrottling: false`.
        let snippet = format!(
            "\n    {GPU_MARKER}\n    app.commandLine.appendSwitch('disable-breakpad');\n    app.commandLine.appendSwitch('disable-logging');\n    if (process.platform !== 'darwin') {{\n        app.commandLine.appendSwitch('ignore-gpu-blacklist');\n        app.commandLine.appendSwitch('enable-gpu-rasterization');\n        app.commandLine.appendSwitch('enable-oop-rasterization');\n        app.commandLine.appendSwitch('enable-zero-copy');\n        app.commandLine.appendSwitch('disable-features', 'CalculateNativeWinOcclusion');{dpi_line}\n    }}"
        );
        out.insert_str(insert_at, &filter_gpu_snippet(&snippet, opts));
    }

    // 2) Replace reimplementProtocols() with Cache Engine v2 + optional auto-priority booster.
    if !opts.dev_skip("cache-v2") && !out.contains(PROTO_MARKER) {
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
        let lite_drones_flag = if opts.no_lite_drones {
            "false"
        } else {
            "true"
        };
        let fix_timers_flag = if opts.no_fix_swf_timers {
            "false"
        } else {
            "true"
        };
        let mute_notifs_js = {
            let quoted: Vec<String> = opts
                .mute_notifs
                .iter()
                .filter(|c| ALL_NOTIF_CATS.contains(&c.as_str()))
                .map(|c| format!("\"{c}\""))
                .collect();
            format!("[{}]", quoted.join(","))
        };
        let editable_transfer_flag = if opts.editable_transfer {
            "true"
        } else {
            "false"
        };
        let vk_tok_flag = if opts.vk_friends_token {
            "true"
        } else {
            "false"
        };
        let bridge_flag = if opts.bridge { "true" } else { "false" };
        let swf_disk_cache_flag = if opts.dev_skip("swf-disk-cache") { "false" } else { "true" };
        let abc_mem_caches_flag = if opts.dev_skip("abc-mem-caches") { "false" } else { "true" };
        let abc_world_gc_flag = if opts.dev_skip("abc-world-gc") { "false" } else { "true" };
        let abc_world_lag_flag = if opts.dev_skip("abc-world-lag") { "false" } else { "true" };
        let abc_no_water_ripple_flag = if opts.dev_skip("abc-no-water-ripple") { "false" } else { "true" };
        let strip_layer_blend_flag = if opts.dev_strip_layer_blend { "true" } else { "false" };
        let wmode_opaque_flag = if opts.dev_wmode_opaque { "true" } else { "false" };

        let body = decompress_lzss(REIMPLEMENT_PROTOCOLS_LZSS)
            .replace("__TURBO_USE_HTTP2__", h2_flag)
            .replace("__TURBO_AUTO_PRIO__", prio_flag)
            .replace("__TURBO_LITE_DRONES__", lite_drones_flag)
            .replace("__TURBO_FIX_SWF_TIMERS__", fix_timers_flag)
            .replace("__TURBO_MUTE_NOTIFS__", &mute_notifs_js)
            .replace("__TURBO_EDITABLE_TRANSFER__", editable_transfer_flag)
            .replace("__TURBO_VK_FRIENDS_TOKEN__", vk_tok_flag)
            .replace("__TURBO_BRIDGE__", bridge_flag)
            .replace("__TURBO_SWF_DISK_CACHE__", swf_disk_cache_flag)
            .replace("__TURBO_ABC_MEM_CACHES__", abc_mem_caches_flag)
            .replace("__TURBO_ABC_WORLD_GC__", abc_world_gc_flag)
            .replace("__TURBO_ABC_WORLD_LAG__", abc_world_lag_flag)
            .replace("__TURBO_ABC_NO_WATER_RIPPLE__", abc_no_water_ripple_flag)
            .replace("__TURBO_STRIP_LAYER_BLEND__", strip_layer_blend_flag)
            .replace("__TURBO_WMODE_OPAQUE__", wmode_opaque_flag);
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
