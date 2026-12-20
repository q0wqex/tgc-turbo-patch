use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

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

    pub fn repack_with_overrides(
        &mut self,
        overrides: &BTreeMap<String, Vec<u8>>,
        out_path: &Path,
    ) -> Result<(), String> {
        let mut new_header = self.header.clone();
        let mut plan: Vec<CopyPlan> = Vec::new();
        let mut cursor: u64 = 0;

        walk_plan(&mut new_header, "", overrides, &mut plan, &mut cursor)?;

        let json_bytes = serde_json::to_vec(&new_header)
            .map_err(|e| format!("Failed to serialize new ASAR header: {e}"))?;
        let json_len = json_bytes.len();
        let pad_len = (4 - (json_len % 4)) % 4;
        let padded_len = json_len + pad_len;

        // Electron ASAR Chromium Pickle header layout (16 bytes):
        // [0..4]  = 4 (payload size of first pickle)
        // [4..8]  = padded_len + 8 (size of second pickle + 4)
        // [8..12] = padded_len + 4 (payload size of second pickle)
        // [12..16]= json_len (string byte length)
        let tmp_path = out_path.with_extension("asar.tmp");
        let mut out = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create {}: {e}", tmp_path.display()))?;

        let mut hdr = [0u8; 16];
        hdr[0..4].copy_from_slice(&4u32.to_le_bytes());
        hdr[4..8].copy_from_slice(&((padded_len + 8) as u32).to_le_bytes());
        hdr[8..12].copy_from_slice(&((padded_len + 4) as u32).to_le_bytes());
        hdr[12..16].copy_from_slice(&(json_len as u32).to_le_bytes());

        out.write_all(&hdr)
            .and_then(|_| out.write_all(&json_bytes))
            .map_err(|e| format!("Failed to write ASAR header: {e}"))?;
        if pad_len > 0 {
            let zeros = vec![0u8; pad_len];
            out.write_all(&zeros)
                .map_err(|e| format!("Failed to write ASAR header padding: {e}"))?;
        }

        let mut buf = vec![0u8; 64 * 1024];
        for item in plan {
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
        drop(out);

        fs::rename(&tmp_path, out_path).map_err(|e| {
            format!(
                "Failed to replace {} with {}: {e}",
                out_path.display(),
                tmp_path.display()
            )
        })?;
        Ok(())
    }
}

enum CopyPlan {
    Original { offset: u64, size: u64 },
    Override { key: String },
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

fn walk_plan(
    node: &mut Value,
    prefix: &str,
    overrides: &BTreeMap<String, Vec<u8>>,
    plan: &mut Vec<CopyPlan>,
    cursor: &mut u64,
) -> Result<(), String> {
    let Some(files) = node.get_mut("files").and_then(|v| v.as_object_mut()) else {
        return Ok(());
    };
    for (name, val) in files.iter_mut() {
        let full = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if val.get("files").is_some() {
            walk_plan(val, &full, overrides, plan, cursor)?;
            continue;
        }
        if val
            .get("unpacked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || val.get("link").is_some()
        {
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
    }
    Ok(())
}
