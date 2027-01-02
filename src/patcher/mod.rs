mod assets;
mod ipc;
mod main_js;
mod renderer;

pub use assets::{
    patch_big_brother, patch_http_service, patch_logger, patch_update_handler,
};
pub use ipc::patch_ipc_controller;
pub use main_js::patch_main_js;
pub use renderer::{patch_index_html_slim, patch_renderer_bundle};

pub const PATCH_MARKER_PREFIX: &str = "TGC_TURBO_PATCH_";
pub const ARGS_MARKER_START: &str = "/* TGC_TURBO_PATCH_ARGS:";

/// Marker appended to patched main.js with the patch options that were used.
pub fn args_marker(args: &[String]) -> String {
    let joined = args.join(" ").replace("*/", "* /");
    format!("\n{ARGS_MARKER_START}{joined} */\n")
}

/// Reads the patch options recorded in a patched main.js (`None` for patches without a marker).
pub fn extract_applied_args(main_js: &str) -> Option<Vec<String>> {
    let start = main_js.rfind(ARGS_MARKER_START)? + ARGS_MARKER_START.len();
    let end = main_js[start..].find("*/")? + start;
    Some(
        main_js[start..end]
            .split_whitespace()
            .map(String::from)
            .collect(),
    )
}

pub fn is_patched_main_js(src: &str) -> bool {
    src.contains(PATCH_MARKER_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::PatchOptions;

    #[test]
    fn compressed_js_templates_decompress_cleanly() {
        let opts = PatchOptions::default();
        let rp = assets::decompress_lzss(assets::REIMPLEMENT_PROTOCOLS_LZSS);
        assert!(rp.starts_with(
            "/* TGC_TURBO_PATCH_PROTO */\nconst { reimplementProtocols, turboSchedulePriorityBoost } = (function () {"
        ));
        assert!(rp.contains("'use strict';"));
        assert!(rp.contains("global.__turboClearCache = turboClearCacheNow;"));
        assert!(rp.trim_end().ends_with("})();"));
        assert!(rp.contains("__TURBO_USE_HTTP2__"));
        assert!(rp.contains("__TURBO_FIX_SWF_TIMERS__"));
        assert!(rp.contains("__TURBO_MUTE_NOTIFS__"));
        assert!(rp.contains("__TURBO_BRIDGE__"));
        assert!(rp.contains("__TURBO_SWF_DISK_CACHE__"));
        assert!(rp.contains("__TURBO_ABC_MEM_CACHES__"));
        assert!(rp.contains("__TURBO_ABC_WORLD_GC__"));
        assert!(rp.contains("__TURBO_ABC_WORLD_LAG__"));
        assert!(rp.contains("__TURBO_ABC_NO_WATER_RIPPLE__"));
        assert!(rp.contains("__TURBO_STRIP_LAYER_BLEND__"));
        assert!(rp.contains("__TURBO_WMODE_OPAQUE__"));
        assert!(rp.contains("turboPatchAbcHideInfoNotifs"));
        assert!(rp.contains("turboFixSwfTimers"));
        assert!(rp.contains("function reimplementProtocols()"));

        let (bb, bb_ok) = patch_big_brother(
            "class BigBrotherController { constructor() { new InfluxDB(); } }",
            &opts,
        );
        assert!(bb_ok);
        assert!(bb.starts_with("/* TGC_TURBO_PATCH_BB */"));
        assert!(bb.contains("class BigBrotherController {"));

        let (hs, hs_ok) = patch_http_service("class HttpService {}", &opts);
        assert!(hs_ok);
        assert!(hs.starts_with("/* TGC_TURBO_PATCH_HTTP */"));
        assert!(hs.contains("Buffer.concat(chunks)"));

        let (lg, lg_ok) =
            patch_logger("class Logger { info() { electronLogger.info(); } }", &opts);
        assert!(lg_ok);
        assert!(lg.starts_with("/* TGC_TURBO_PATCH_LOGGER */"));
        assert!(lg.contains("{10,}"));
    }

    #[test]
    fn index_html_slim_removes_only_es5_nomodule_scripts() {
        let opts = PatchOptions::default();
        let html = r#"<html><body><script src="runtime-es2015.js" type="module"></script><script src="runtime-es5.js" nomodule defer></script><script src="main-es2015.js" type="module"></script><script src="main-es5.js" nomodule defer></script></body></html>"#;
        let (out, n) = patch_index_html_slim(html, &opts);
        assert_eq!(n, 2);
        assert!(out.contains("runtime-es2015.js"));
        assert!(out.contains("main-es2015.js"));
        assert!(!out.contains("-es5.js"));
    }

    #[test]
    fn dev_skip_works_via_patch_options() {
        let mut opts = PatchOptions::default();
        opts.dev_skip.push("bigbrother".to_string());
        opts.dev_skip.push("index-html".to_string());
        let src = "class BigBrotherController { constructor() { new InfluxDB(); } }";
        let (bb, bb_ok) = patch_big_brother(src, &opts);
        assert!(!bb_ok);
        assert_eq!(bb, src);

        let html = r#"<script src="main-es5.js" nomodule defer></script>"#;
        let (out, n) = patch_index_html_slim(html, &opts);
        assert_eq!(n, 0);
        assert_eq!(out, html);
    }

    #[test]
    fn renderer_wmode_opaque_is_opt_in() {
        let src = r#"const p={allowScriptAccess:"always",allownetworking:"all",wmode:"transparent"};"#;
        let def = PatchOptions::default();
        let (out_def, st_def) = patch_renderer_bundle(src, &def);
        assert!(!st_def.wmode_opaque);
        assert_eq!(out_def, src);

        let mut on = PatchOptions::default();
        on.dev_wmode_opaque = true;
        let (out_on, st_on) = patch_renderer_bundle(src, &on);
        assert!(st_on.wmode_opaque);
        assert!(out_on.contains(r#"allownetworking:"all",wmode:"opaque""#));
    }
}
