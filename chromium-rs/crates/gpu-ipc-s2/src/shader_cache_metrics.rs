// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/host/shader_cache_metrics.h` and `shader_cache_metrics.cc`.
//!
//! The C++ records to the global UMA system. Here the caller passes the
//! `Histograms` to record into. `kRecordShaderCacheDiskSize` is `BUILDFLAG(IS_WIN)`,
//! which is false on Linux and ChromeOS; `RecordShaderCacheDiskSize` itself
//! does not check it, as in C++.

use std::fs;
use std::path::Path;

use chromium_base::metrics::Histograms;

/// `gpu::kRecordShaderCacheDiskSize`: `BUILDFLAG(IS_WIN)`. Linux and ChromeOS
/// are not Windows, so this is false here.
pub const RECORD_SHADER_CACHE_DISK_SIZE: bool = cfg!(windows);

/// `base::DirectoryExists`: true if `path` is a directory. An error reading the
/// path is the same as no directory.
fn directory_exists(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

/// `base::ComputeDirectorySize`: the sum of the sizes of the regular files in
/// `root`, including those in subdirectories. Entries that cannot be read are
/// skipped, as the C++ enumerator does. Symbolic links are not followed.
fn compute_directory_size(root: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    total
}

/// `gpu::RecordShaderCacheDiskSize`: records the total on-disk size of
/// `cache_dir` (including subdirectories) to the
/// `GPU.ShaderCache.DiskSize.<cache_name>` histogram, in KB. Nothing is
/// recorded if `cache_dir` does not exist. This performs blocking file I/O.
///
/// The C++ histogram has 100 buckets from 1 KB up to 64 GB, exclusive, and the
/// size in KB is saturated to the range of `int`, as `base::saturated_cast<int>`.
/// `Histograms` keeps each sample as it is, so the bucket layout is not applied
/// here (see lib.rs).
pub fn record_shader_cache_disk_size(histograms: &Histograms, cache_name: &str, cache_dir: &Path) {
    if !directory_exists(cache_dir) {
        return;
    }
    let size_kb = compute_directory_size(cache_dir) / 1024;
    let sample = i32::try_from(size_kb).unwrap_or(i32::MAX);
    histograms.record(
        &format!("GPU.ShaderCache.DiskSize.{cache_name}"),
        i64::from(sample),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

    /// A unique, empty directory for one test.
    fn unique_temp_dir() -> std::path::PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gpu-ipc-s2-shader-cache-metrics-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    const HISTOGRAM: &str = "GPU.ShaderCache.DiskSize.GlShaders";

    #[test]
    fn records_directory_size_in_kb() {
        let temp_dir = unique_temp_dir();
        let cache_dir = temp_dir.join("GPUCache");
        let sub_dir = cache_dir.join("index-dir");
        fs::create_dir_all(&sub_dir).expect("create sub dir");
        fs::write(cache_dir.join("data"), vec![b'x'; 10 * 1024]).expect("write data");
        fs::write(sub_dir.join("index"), vec![b'x'; 20 * 1024]).expect("write index");

        let histograms = Histograms::default();
        record_shader_cache_disk_size(&histograms, "GlShaders", &cache_dir);

        // Files in subdirectories are included.
        assert_eq!(histograms.samples(HISTOGRAM), vec![30]);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn does_not_record_missing_directory() {
        let temp_dir = unique_temp_dir();
        let histograms = Histograms::default();
        record_shader_cache_disk_size(&histograms, "GlShaders", &temp_dir.join("GPUCache"));
        assert_eq!(histograms.total(HISTOGRAM), 0);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn a_file_is_not_a_cache_directory() {
        let temp_dir = unique_temp_dir();
        let file = temp_dir.join("GPUCache");
        fs::write(&file, b"x").expect("write file");
        let histograms = Histograms::default();
        record_shader_cache_disk_size(&histograms, "GlShaders", &file);
        assert_eq!(histograms.total(HISTOGRAM), 0);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn size_below_one_kb_records_zero() {
        let temp_dir = unique_temp_dir();
        fs::write(temp_dir.join("data"), vec![b'x'; 1023]).expect("write data");
        let histograms = Histograms::default();
        record_shader_cache_disk_size(&histograms, "GlShaders", &temp_dir);
        assert_eq!(histograms.samples(HISTOGRAM), vec![0]);
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
