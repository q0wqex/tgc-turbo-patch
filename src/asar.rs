use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub struct RepackStats {
    pub files_kept: usize,
    pub files_pruned: usize,
    pub bytes_written: u64,
    pub header_json_bytes: usize,
}

pub struct AsarArchive {
    file: File,
    data_offset: u64,
    header: Value,
}

impl AsarArchive {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file =
            File::open(path).map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
        let mut hdr = [0u8; 16];
        file.read_exact(&mut hdr)
            .map_err(|e| format!("Failed to read ASAR header: {e}"))?;

        let magic = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        if magic != 4 {
            return Err(format!("Invalid ASAR header magic: {magic}"));
        }
        let header_size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
        let json_len = u32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]) as usize;
        let data_offset = 8 + header_size;
        if header_size < (json_len as u64).saturating_add(8) {
            return Err("Corrupt ASAR header lengths".to_string());
        }

        let mut json_bytes = vec![0u8; json_len];
        file.read_exact(&mut json_bytes)
            .map_err(|e| format!("Failed to read ASAR header JSON: {e}"))?;
        let header: Value = serde_json::from_slice(&json_bytes)
            .map_err(|e| format!("Failed to parse ASAR header JSON: {e}"))?;

        Ok(Self {
            file,
            data_offset,
            header,
        })
    }

    pub fn check_writable(path: &Path) -> Result<(), String> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map(|_| ())
            .map_err(|e| {
                format!(
                    "Cannot write to {} ({e}). Please close Tortuga Game Club completely and try again.",
                    path.display()
                )
            })
    }

    pub fn find_files_matching<F>(&self, predicate: F) -> Vec<String>
    where
        F: Fn(&str) -> bool,
    {
        let mut found = Vec::new();
        walk_find(&self.header, "", &predicate, &mut found);
        found
    }

    fn lookup_entry<'a>(&'a self, rel_path: &str) -> Result<&'a Value, String> {
        let mut cur = &self.header;
        for part in rel_path.split('/').filter(|p| !p.is_empty()) {
            cur = cur
                .get("files")
                .and_then(|f| f.get(part))
                .ok_or_else(|| format!("Entry not found in ASAR: {rel_path}"))?;
        }
        Ok(cur)
    }

    pub fn has_file(&self, rel_path: &str) -> bool {
        self.lookup_entry(rel_path)
            .map(|v| v.get("files").is_none())
            .unwrap_or(false)
    }

    pub fn read_file(&mut self, rel_path: &str) -> Result<Vec<u8>, String> {
        let entry = self.lookup_entry(rel_path)?;
        if entry
            .get("unpacked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            return Err(format!("File is unpacked: {rel_path}"));
        }
        let size = entry
            .get("size")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("Missing size for {rel_path}"))? as usize;
        let offset_str = entry
            .get("offset")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Missing offset for {rel_path}"))?;
        let offset = offset_str
            .parse::<u64>()
            .map_err(|e| format!("Invalid offset for {rel_path}: {e}"))?;

        self.file
            .seek(SeekFrom::Start(self.data_offset + offset))
            .map_err(|e| format!("Seek failed for {rel_path}: {e}"))?;
        let mut buf = vec![0u8; size];
        self.file
            .read_exact(&mut buf)
            .map_err(|e| format!("Read failed for {rel_path}: {e}"))?;
        Ok(buf)
    }

    pub fn read_file_if_exists(&mut self, rel_path: &str) -> Result<Option<Vec<u8>>, String> {
        if !self.has_file(rel_path) {
            return Ok(None);
        }
        match self.read_file(rel_path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.contains("unpacked") => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Computes a safe set of ASAR paths to prune when `--slim` is enabled:
    /// - Unused `node_modules` packages outside the transitive closure of runtime `require()` calls
    ///   (always preserving any package that contains `unpacked` files).
    /// - Legacy ES5 differential-loading bundles when matching ES2015 module bundles exist.
    pub fn compute_slim_prune_list(&mut self) -> BTreeSet<String> {
        let mut prune = BTreeSet::new();

        // 1) Collect direct runtime package roots from app code (excluding tests & karma).
        let mut roots: BTreeSet<String> = [
            "alert-node",
            "auto-launch",
            "custom-electron-titlebar",
            "electron-is-dev",
            "electron-localshortcut",
            "electron-log",
            "electron-push-receiver",
            "electron-updater",
            "get-user-locale",
            "influx",
            "jquery",
            "socks5-https-client",
            "uuid",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let app_sources = self.find_files_matching(|p| {
            if p.starts_with("node_modules/") || p.starts_with("test/") || p == "karma.conf.js" {
                return false;
            }
            if p.starts_with("dist/") {
                return p == "dist/index.html"
                    || (p.starts_with("dist/main-es2015") && p.ends_with(".js"));
            }
            p.ends_with(".js")
        });

        for src_path in app_sources {
            if let Ok(Some(bytes)) = self.read_file_if_exists(&src_path) {
                let text = String::from_utf8_lossy(&bytes);
                for req in extract_require_names(&text) {
                    if !req.starts_with('.') {
                        let pkg = if req.starts_with('@') {
                            let mut parts = req.split('/');
                            match (parts.next(), parts.next()) {
                                (Some(a), Some(b)) => format!("{a}/{b}"),
                                _ => req,
                            }
                        } else {
                            req.split('/').next().unwrap_or(&req).to_string()
                        };
                        if !pkg.is_empty() {
                            roots.insert(pkg);
                        }
                    }
                }
            }
        }

        // 2) BFS transitive closure over dependencies + optionalDependencies inside node_modules
        //    AND inside any nested `node_modules/` directories of kept packages (hoisted deps!).
        let mut keep: BTreeSet<String> = BTreeSet::new();
        let mut queue: VecDeque<String> = roots.into_iter().collect();

        while let Some(pkg) = queue.pop_front() {
            if !keep.insert(pkg.clone()) {
                continue;
            }
            let pkg_root = format!("node_modules/{pkg}");
            let pkg_jsons = self.find_files_matching(|p| {
                if !p.starts_with(&pkg_root) || !p.ends_with("/package.json") {
                    return false;
                }
                let rel = &p[pkg_root.len()..];
                rel == "/package.json" || rel.starts_with("/node_modules/")
            });
            for pj_path in pkg_jsons {
                if let Ok(Some(bytes)) = self.read_file_if_exists(&pj_path) {
                    if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                        for sec in ["dependencies", "optionalDependencies"] {
                            if let Some(deps) = val.get(sec).and_then(|v| v.as_object()) {
                                for dep_name in deps.keys() {
                                    if !keep.contains(dep_name) {
                                        queue.push_back(dep_name.clone());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 3) Enumerate top-level & @scope/pkg directories in node_modules.
        if let Some(nm_files) = self
            .header
            .get("files")
            .and_then(|f| f.get("node_modules"))
            .and_then(|n| n.get("files"))
            .and_then(|f| f.as_object())
        {
            for (name, val) in nm_files {
                if name.starts_with('@') {
                    if let Some(scoped) = val.get("files").and_then(|f| f.as_object()) {
                        for (sub, sval) in scoped {
                            let pkg = format!("{name}/{sub}");
                            if !keep.contains(&pkg) && !contains_unpacked(sval) {
                                prune.insert(format!("node_modules/{pkg}"));
                            }
                        }
                    }
                } else if !keep.contains(name) && !contains_unpacked(val) {
                    prune.insert(format!("node_modules/{name}"));
                }
            }
        }

        // 4) Prune legacy ES5 bundles if matching ES2015 bundles exist.
        let es5_bundles = self.find_files_matching(|p| {
            p.starts_with("dist/")
                && p.ends_with(".js")
                && (p.contains("-es5.") && !p.contains("-es2015."))
        });
        for es5 in es5_bundles {
            let es2015 = es5.replace("-es5.", "-es2015.");
            if self.has_file(&es2015) {
                prune.insert(es5);
            }
        }

        prune
    }

    pub fn repack_with_overrides_and_prune(
        &mut self,
        overrides: &BTreeMap<String, Vec<u8>>,
        pruned_prefixes: &BTreeSet<String>,
        out_path: &Path,
    ) -> Result<RepackStats, String> {
        let mut new_header = self.header.clone();
        let mut plan: Vec<CopyPlan> = Vec::new();
        let mut cursor: u64 = 0;
        let mut files_kept = 0usize;
        let mut files_pruned = 0usize;

        walk_plan(
            &mut new_header,
            "",
            overrides,
            pruned_prefixes,
            &mut plan,
            &mut cursor,
            &mut files_kept,
            &mut files_pruned,
        )?;

        // Coalesce contiguous original extents to avoid tens of thousands of tiny seeks/reads.
        let mut coalesced: Vec<CopyPlan> = Vec::with_capacity(plan.len());
        for item in plan {
            match (coalesced.last_mut(), item) {
                (
                    Some(CopyPlan::Original {
                        offset: prev_off,
                        size: prev_sz,
                    }),
                    CopyPlan::Original { offset, size },
                ) if *prev_off + *prev_sz == offset => {
                    *prev_sz += size;
                }
                (_, next) => coalesced.push(next),
            }
        }

        let json_bytes = serde_json::to_vec(&new_header)
            .map_err(|e| format!("Failed to serialize new ASAR header: {e}"))?;
        let json_len = json_bytes.len();
        let pad_len = (4 - (json_len % 4)) % 4;
        let padded_len = json_len + pad_len;

        let tmp_path = out_path.with_extension("asar.tmp");
        let write_result = (|| -> Result<u64, String> {
            let mut out = File::create(&tmp_path)
                .map_err(|e| format!("Failed to create {}: {e}", tmp_path.display()))?;

            // Electron ASAR Chromium Pickle header layout (16 bytes):
            // [0..4]  = 4 (payload size of first pickle)
            // [4..8]  = padded_len + 8 (size of second pickle + 4)
            // [8..12] = padded_len + 4 (payload size of second pickle)
            // [12..16]= json_len (string byte length)
            let mut hdr = [0u8; 16];
            hdr[0..4].copy_from_slice(&4u32.to_le_bytes());
            hdr[4..8].copy_from_slice(&((padded_len + 8) as u32).to_le_bytes());
            hdr[8..12].copy_from_slice(&((padded_len + 4) as u32).to_le_bytes());
            hdr[12..16].copy_from_slice(&(json_len as u32).to_le_bytes());

            out.write_all(&hdr)
                .and_then(|_| out.write_all(&json_bytes))
                .map_err(|e| format!("Failed to write ASAR header: {e}"))?;
            if pad_len > 0 {
                let zeros = [0u8; 4];
                out.write_all(&zeros[..pad_len])
                    .map_err(|e| format!("Failed to write ASAR header padding: {e}"))?;
            }

            let mut buf = vec![0u8; 1024 * 1024]; // 1 MB linear copy buffer
            for item in coalesced {
                match item {
                    CopyPlan::Original { offset, size } => {
                        self.file
                            .seek(SeekFrom::Start(self.data_offset + offset))
                            .map_err(|e| format!("Seek failed during repack: {e}"))?;
                        let mut remaining = size;
                        while remaining > 0 {
                            let chunk = remaining.min(buf.len() as u64) as usize;
                            self.file
                                .read_exact(&mut buf[..chunk])
                                .map_err(|e| format!("Read failed during repack: {e}"))?;
                            out.write_all(&buf[..chunk])
                                .map_err(|e| format!("Write failed during repack: {e}"))?;
                            remaining -= chunk as u64;
                        }
                    }
                    CopyPlan::Override { key } => {
                        let data = overrides
                            .get(&key)
                            .ok_or_else(|| format!("Missing override data for {key}"))?;
                        out.write_all(data)
                            .map_err(|e| format!("Write failed for override {key}: {e}"))?;
                    }
                }
            }

            out.flush()
                .map_err(|e| format!("Flush failed for {}: {e}", tmp_path.display()))?;
            let total = out.stream_position().unwrap_or(0);
            drop(out);

            fs::rename(&tmp_path, out_path).map_err(|e| {
                format!(
                    "Failed to replace {} with {}: {e}",
                    out_path.display(),
                    tmp_path.display()
                )
            })?;
            Ok(total)
        })();

        match write_result {
            Ok(bytes_written) => Ok(RepackStats {
                files_kept,
                files_pruned,
                bytes_written,
                header_json_bytes: json_len,
            }),
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                Err(e)
            }
        }
    }
}

enum CopyPlan {
    Original { offset: u64, size: u64 },
    Override { key: String },
}

fn contains_unpacked(node: &Value) -> bool {
    if node
        .get("unpacked")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return true;
    }
    if let Some(files) = node.get("files").and_then(|v| v.as_object()) {
        for v in files.values() {
            if contains_unpacked(v) {
                return true;
            }
        }
    }
    false
}

fn count_leaf_files(node: &Value) -> usize {
    if let Some(files) = node.get("files").and_then(|v| v.as_object()) {
        files.values().map(count_leaf_files).sum()
    } else {
        1
    }
}

fn extract_require_names(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let needle = b"require(";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && (bytes[j] == b'\'' || bytes[j] == b'"') {
                let quote = bytes[j];
                let start = j + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != quote && end - start < 120 {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == quote && end > start {
                    if let Ok(s) = std::str::from_utf8(&bytes[start..end]) {
                        out.push(s.to_string());
                    }
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn walk_find<F>(node: &Value, prefix: &str, predicate: &F, out: &mut Vec<String>)
where
    F: Fn(&str) -> bool,
{
    let Some(files) = node.get("files").and_then(|v| v.as_object()) else {
        return;
    };
    for (name, val) in files {
        let full = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if val.get("files").is_some() {
            walk_find(val, &full, predicate, out);
        } else if predicate(&full) {
            out.push(full);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_plan(
    node: &mut Value,
    prefix: &str,
    overrides: &BTreeMap<String, Vec<u8>>,
    pruned_prefixes: &BTreeSet<String>,
    plan: &mut Vec<CopyPlan>,
    cursor: &mut u64,
    files_kept: &mut usize,
    files_pruned: &mut usize,
) -> Result<(), String> {
    let Some(files) = node.get_mut("files").and_then(|v| v.as_object_mut()) else {
        return Ok(());
    };

    let keys: Vec<String> = files.keys().cloned().collect();
    for name in keys {
        let full = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if pruned_prefixes.contains(&full) && !overrides.contains_key(&full) {
            if let Some(removed) = files.remove(&name) {
                *files_pruned += count_leaf_files(&removed);
            }
            continue;
        }

        let Some(val) = files.get_mut(&name) else {
            continue;
        };

        if val.get("files").is_some() {
            walk_plan(
                val,
                &full,
                overrides,
                pruned_prefixes,
                plan,
                cursor,
                files_kept,
                files_pruned,
            )?;
            // Clean up empty directories created by pruning.
            let is_empty = val
                .get("files")
                .and_then(|v| v.as_object())
                .map(|m| m.is_empty())
                .unwrap_or(false);
            if is_empty {
                files.remove(&name);
            }
            continue;
        }
        if val
            .get("unpacked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || val.get("link").is_some()
        {
            *files_kept += 1;
            continue;
        }

        let obj = val
            .as_object_mut()
            .ok_or_else(|| format!("Invalid ASAR entry for {full}"))?;

        if let Some(new_data) = overrides.get(&full) {
            let new_size = new_data.len() as u64;
            obj.insert("offset".to_string(), Value::String(cursor.to_string()));
            obj.insert("size".to_string(), Value::from(new_size));
            obj.remove("integrity");
            plan.push(CopyPlan::Override { key: full });
            *cursor += new_size;
        } else {
            let orig_offset = obj
                .get("offset")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("Missing offset for {full}"))?
                .parse::<u64>()
                .map_err(|e| format!("Invalid offset for {full}: {e}"))?;
            let orig_size = obj
                .get("size")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| format!("Missing size for {full}"))?;
            obj.insert("offset".to_string(), Value::String(cursor.to_string()));
            plan.push(CopyPlan::Original {
                offset: orig_offset,
                size: orig_size,
            });
            *cursor += orig_size;
        }
        *files_kept += 1;
    }
    Ok(())
}
