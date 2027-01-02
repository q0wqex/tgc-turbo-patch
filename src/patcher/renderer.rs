use crate::options::PatchOptions;

pub struct RendererPatchStats {
    pub log_muted: bool,
    pub self_profile_cached: bool,
    pub friends_cached: bool,
    pub vk_friends_token: bool,
    pub wmode_opaque: bool,
}

pub fn patch_renderer_bundle(src: &str, opts: &PatchOptions) -> (String, RendererPatchStats) {
    let mut out = src.to_string();
    let mut stats = RendererPatchStats {
        log_muted: false,
        self_profile_cached: false,
        friends_cached: false,
        vk_friends_token: false,
        wmode_opaque: false,
    };

    // Note: wmode defaults to "transparent". Switching to "opaque" is opt-in via Dev menu (--dev-wmode-opaque).
    if opts.dev_wmode_opaque {
        let old_wmode = "allownetworking:\"all\",wmode:\"transparent\"";
        if out.contains(old_wmode) {
            out = out.replace(old_wmode, "allownetworking:\"all\",wmode:\"opaque\"");
            stats.wmode_opaque = true;
        }
    }

    // 1) Silence low-level Flash TGC.log() calls (saves IPC + disk writes; keep warn/error).
    let log_es2015 = "logFromFlash(t,e){t<2?console.log(e):t<3?console.warn(e):console.error(e)}";
    if !opts.dev_skip("renderer-log") && out.contains(log_es2015) {
        out = out.replace(
            log_es2015,
            "logFromFlash(t,e){t<2?0:t<3?console.warn(e):console.error(e)}",
        );
        stats.log_muted = true;
    }

    // 3) Avoid redundant blocking VK users.get HTTP call for the player's own profile at startup.
    let self_es2015 = "getUserProfiles(t){return this.ensureValidToken().then(()=>this.getUserProfilesData(t)).then(t=>this.parseUserProfiles(t))";
    if !opts.dev_skip("renderer-selfprofile") && out.contains(self_es2015) {
        out = out.replace(
            self_es2015,
            "getUserProfiles(t){if(t&&1===t.length){const e=this.createSelfProfile(t);if(e)return Promise.resolve([e])}return this.ensureValidToken().then(()=>this.getUserProfilesData(t)).then(t=>this.parseUserProfiles(t))",
        );
        stats.self_profile_cached = true;
    }
    let self_es5 = "key:\"getUserProfiles\",value:function(t){var e=this;return this.ensureValidToken().then((function(){return e.getUserProfilesData(t)})).then((function(t){return e.parseUserProfiles(t)}))";
    if !opts.dev_skip("renderer-selfprofile") && out.contains(self_es5) {
        out = out.replace(
            self_es5,
            "key:\"getUserProfiles\",value:function(t){var e=this;if(t&&1===t.length){var n=this.createSelfProfile(t);if(n)return Promise.resolve([n])}return this.ensureValidToken().then((function(){return e.getUserProfilesData(t)})).then((function(t){return e.parseUserProfiles(t)}))",
        );
        stats.self_profile_cached = true;
    }

    // 4) Dual-token mode (`--vk-friends-token`): keep official VK ID (54440519) for TGC login,
    //    and fetch friends.get / users.get with a separate legacy offline token (7577599).
    let fr_es2015 = "getFriendProfiles(){return this.ensureValidToken().then(()=>this.getFriendProfilesData()).then(t=>this.parseUserProfiles(t.items))}";
    let usr_es2015 = "getUserProfilesData(t){const e=this._apiUrl+\"users.get\",n={user_ids:t.join(\",\"),v:this._apiVersion,access_token:this.getAccessToken(),fields:\"sex,bdate,city,country,nickname,photo_100,email\"};return this.callSocialApi(e,n)}";
    if opts.vk_friends_token && out.contains(fr_es2015) && out.contains(usr_es2015) {
        let fr_dual = "getFriendProfiles(){const k=\"tgc_vk_friends_token\";if(this._tgcFr&&Date.now()-this._tgcFrTs<12e4)return Promise.resolve(this._tgcFr);const g=()=>{try{const v=localStorage.getItem(k);if(v)return Promise.resolve(v)}catch(a){}if(this._tgcFrTokP)return this._tgcFrTokP;const u=\"https://oauth.vk.ru/authorize?\"+lm.stringify({state:Math.floor(1e4*Math.random()),response_type:\"token\",client_id:\"7577599\",scope:\"friends,offline\",display:\"popup\",revoke:0,redirect_uri:this._authRedirectUrl});return this._tgcFrTokP=this._ipcService.applyExternalOauth(\"vkOauth\",u).then(r=>{this._tgcFrTokP=null;const e=r&&r[0];if(!e||!e.access_token)throw new Error(\"No friends access_token\");try{localStorage.setItem(k,e.access_token)}catch(a){}return e.access_token},err=>{throw this._tgcFrTokP=null,err}),this._tgcFrTokP};return g().then(tok=>(this._tgcFrTok=tok,this.callSocialApi(this._apiUrl+\"friends.get\",{v:this._apiVersion,access_token:tok,fields:\"sex,bdate,city,country,nickname,photo_100,email\"}).catch(err=>{try{localStorage.removeItem(k)}catch(a){}throw this._tgcFrTok=null,err}))).then(t=>{const e=this.parseUserProfiles(t.items||[]);return this._tgcFr=e,this._tgcFrTs=Date.now(),e})}";
        let usr_dual = "getUserProfilesData(t){let tok=this._tgcFrTok;if(!tok)try{tok=localStorage.getItem(\"tgc_vk_friends_token\")}catch(a){}const e=this._apiUrl+\"users.get\",n={user_ids:t.join(\",\"),v:this._apiVersion,access_token:tok||this.getAccessToken(),fields:\"sex,bdate,city,country,nickname,photo_100,email\"};return this.callSocialApi(e,n)}";
        let old_ext = "e.push(\"access_token=\"+t.socialUser.accessToken),e.push(\"auth_token=\"+t.tokenPair.accessToken),e.push(\"auth_token_expire_in=\"+t.tokenPair.accessExpiresIn),e.push(\"auth_token_time_delta=\"+t.timeDelta),e.push(\"tgc_id=\"+t.userId),e.push(\"session_secret_key=\"+t.socialUser.sessionSecretKey),e.push(\"cc=ru\"),e.push(\"locale=ru\"),e.push(\"app_id=\"+t.socialUser.appId)";
        let new_ext = "e.push(\"access_token=\"+((()=>{try{return localStorage.getItem(\"tgc_vk_friends_token\")}catch(a){return null}})()||t.socialUser.accessToken)),e.push(\"auth_token=\"+t.tokenPair.accessToken),e.push(\"auth_token_expire_in=\"+t.tokenPair.accessExpiresIn),e.push(\"auth_token_time_delta=\"+t.timeDelta),e.push(\"tgc_id=\"+t.userId),e.push(\"session_secret_key=\"+t.socialUser.sessionSecretKey),e.push(\"cc=ru\"),e.push(\"locale=ru\"),e.push(\"app_id=\"+((()=>{try{return localStorage.getItem(\"tgc_vk_friends_token\")}catch(a){return null}})()?\"7577599\":t.socialUser.appId))";
        let old_bdate = "parseBdate(t){var e=t.split(\".\");";
        let new_bdate = "parseBdate(t){var e=(t||\"\").split(\".\");";
        out = out
            .replace(fr_es2015, fr_dual)
            .replace(usr_es2015, usr_dual)
            .replace(old_ext, new_ext)
            .replace(old_bdate, new_bdate);
        stats.vk_friends_token = true;
        stats.friends_cached = true;
    } else if !opts.dev_skip("renderer-friends") && out.contains(fr_es2015) {
        out = out.replace(
            fr_es2015,
            "getFriendProfiles(){if(this._tgcFr&&Date.now()-this._tgcFrTs<12e4)return Promise.resolve(this._tgcFr);return this.ensureValidToken().then(()=>this.getFriendProfilesData()).then(t=>{const e=this.parseUserProfiles(t.items);return this._tgcFr=e,this._tgcFrTs=Date.now(),e})}",
        );
        stats.friends_cached = true;
    }
    let fr_es5 = "key:\"getFriendProfiles\",value:function(){var t=this;return this.ensureValidToken().then((function(){return t.getFriendProfilesData()})).then((function(e){return t.parseUserProfiles(e.items)}))}";
    if !opts.dev_skip("renderer-friends") && out.contains(fr_es5) {
        out = out.replace(
            fr_es5,
            "key:\"getFriendProfiles\",value:function(){var t=this;if(this._tgcFr&&Date.now()-this._tgcFrTs<12e4)return Promise.resolve(this._tgcFr);return this.ensureValidToken().then((function(){return t.getFriendProfilesData()})).then((function(e){var n=t.parseUserProfiles(e.items);return t._tgcFr=n,t._tgcFrTs=Date.now(),n}))}",
        );
        stats.friends_cached = true;
    }

    (out, stats)
}

/// Removes `<script ... nomodule ...></script>` tags pointing at pruned ES5 bundles in `--slim` mode.
pub fn patch_index_html_slim(src: &str, opts: &PatchOptions) -> (String, usize) {
    if opts.dev_skip("index-html") {
        return (src.to_string(), 0);
    }
    let mut out = String::with_capacity(src.len());
    let mut removed = 0usize;
    let mut cursor = 0usize;
    while let Some(rel_pos) = src[cursor..].find("<script ") {
        let pos = cursor + rel_pos;
        out.push_str(&src[cursor..pos]);
        let Some(end_rel) = src[pos..].find("</script>") else {
            cursor = pos;
            break;
        };
        let end = pos + end_rel + "</script>".len();
        let tag = &src[pos..end];
        if tag.contains(" nomodule") && tag.contains("-es5.") {
            removed += 1;
        } else {
            out.push_str(tag);
        }
        cursor = end;
    }
    out.push_str(&src[cursor..]);
    (out, removed)
}
