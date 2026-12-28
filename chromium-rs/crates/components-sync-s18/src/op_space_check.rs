// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/op_space_check.h` and `op_space_check.cc`.
//!
//! The C++ runs the disk measurements on a thread pool and replies on the
//! calling sequence. Here the measurements run on the calling thread before
//! [`space_check_operation`] returns, and the reply is posted to the given
//! [`TaskQueue`]: the event and the result callback run there, in the order
//! that the C++ reply uses. The returned closure is `base::DoNothing()`.
//!
//! The feature `UrlFetcherPartialDownloadResume` is declared in
//! `url_fetcher_downloader.cc`, which no crate ports yet, so its declaration is
//! repeated here with the same name and default.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use chromium_base::value::Dict;
use components_update_client_s1::pipeline_util::make_simple_operation_event;
use components_update_client_s1::protocol_definition::protocol_request::EVENT_DOWNLOAD;
use components_update_client_s1::protocol_parser::Pipeline;
use components_update_client_s1::update_client_errors::{
    CategorizedError, CrxDownloaderError, ErrorCategory,
};
use components_zucchini_s2::utils::{
    delete_file, delete_path_recursively, get_partial_download_app_dir, get_partial_download_dir,
    get_temp_directory, system_time_to_time, SystemClock, PARTIAL_DOWNLOAD_TTL,
    PARTIAL_PAYLOAD_FILE_NAME, URL_FETCHER_PARTIAL_DIR,
};
use crypto_s1::primitives::Primitives;

/// `kUrlFetcherPartialDownloadResume`, from `url_fetcher_downloader.cc`.
pub const URL_FETCHER_PARTIAL_DOWNLOAD_RESUME: Feature = Feature {
    name: "UrlFetcherPartialDownloadResume",
    enabled_by_default: true,
};

/// `SpaceCheckResult`: the space that is available and the space that is
/// required, both in bytes. A negative available value means that the
/// measurement failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceCheckResult {
    pub available_bytes: i64,
    pub required_bytes: i64,
}

/// `OtherFreshEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OtherFreshEntry {
    path: PathBuf,
    bytes: i64,
    last_modified: Time,
}

/// `AppPartialCacheSummary`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AppPartialCacheSummary {
    reusable_bytes: i64,
    expired_or_invalid_entries: Vec<PathBuf>,
    other_fresh_entries: Vec<OtherFreshEntry>,
    other_fresh_bytes: i64,
}

/// `ReclaimContext`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReclaimContext {
    partial_root: PathBuf,
    app_dir: PathBuf,
    cache_available_bytes: i64,
    same_volume: Option<bool>,
}

/// The `base::File::Info` fields that this file uses.
#[derive(Clone, Copy, Debug)]
struct FileInfo {
    is_directory: bool,
    size: i64,
    last_modified: Time,
}

/// `are_same_volume`: whether two paths are on the same volume, or unknown.
pub type AreSameVolume = dyn Fn(&Path, &Path) -> Option<bool>;

/// `DownloadTargets`: `base::flat_map` from the hash directory name to bytes.
type DownloadTargets = BTreeMap<OsString, i64>;

/// `base::IsLink`: a symbolic link, not followed.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

/// `base::DirectoryExists`: follows links.
fn directory_exists(path: &Path) -> bool {
    fs::metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

/// `base::GetFileInfo`: follows links. Fails if the metadata or the
/// modification time cannot be read.
fn get_file_info(path: &Path) -> Option<FileInfo> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    Some(FileInfo {
        is_directory: metadata.is_dir(),
        size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        last_modified: system_time_to_time(modified),
    })
}

/// `base::ClampAdd` for `int64_t`.
fn clamp_add(a: i64, b: i64) -> i64 {
    a.saturating_add(b)
}

/// The base name of a path as an `OsString`, or an empty one.
fn base_name(path: &Path) -> OsString {
    path.file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default()
}

/// `CalculateRequiredDiskSpace`.
fn calculate_required_disk_space(pipeline: &Pipeline) -> i64 {
    let mut download_size: i64 = 0;
    let mut expected_crx_size: i64 = 0;
    for op in &pipeline.operations {
        if op.type_ == "download" {
            download_size = clamp_add(download_size, op.size);
        } else if op.type_ == "crx3" {
            expected_crx_size = clamp_add(expected_crx_size, op.size);
        }
    }
    clamp_add(
        clamp_add(download_size, expected_crx_size),
        if download_size != expected_crx_size {
            expected_crx_size
        } else {
            0
        },
    )
}

/// `CollectDownloadTargets`. Gives no targets if the cache root is absent or
/// empty, or if `id` is empty.
fn collect_download_targets(
    primitives: &dyn Primitives,
    pipeline: &Pipeline,
    download_cache_root: Option<&Path>,
    id: &str,
) -> DownloadTargets {
    let mut targets = DownloadTargets::new();
    let root = match download_cache_root {
        Some(root) if !root.as_os_str().is_empty() && !id.is_empty() => root,
        _ => return targets,
    };
    for op in &pipeline.operations {
        if op.type_ == "download" && op.size > 0 {
            let hash_dir = get_partial_download_dir(primitives, root, id, &op.sha256_out);
            if !hash_dir.as_os_str().is_empty() {
                let key = base_name(&hash_dir);
                let entry = targets.entry(key).or_insert(0);
                *entry = clamp_add(*entry, op.size);
            }
        }
    }
    targets
}

/// `CollectProtectedHashes`: the target names and the protected hashes.
fn collect_protected_hashes(
    primitives: &dyn Primitives,
    download_targets: &DownloadTargets,
    protected_download_hashes: &[String],
    download_cache_root: &Path,
    id: &str,
) -> BTreeSet<OsString> {
    let mut keys: BTreeSet<OsString> = download_targets.keys().cloned().collect();
    for hash in protected_download_hashes {
        let hash_dir = get_partial_download_dir(primitives, download_cache_root, id, hash);
        if !hash_dir.as_os_str().is_empty() {
            keys.insert(base_name(&hash_dir));
        }
    }
    keys
}

/// `ClassifyAppPartialEntry`: sorts one entry of the app's partial directory
/// into the summary.
#[allow(clippy::too_many_arguments)]
fn classify_app_partial_entry(
    entry: &Path,
    is_directory: bool,
    download_targets: &DownloadTargets,
    protected_hashes: &BTreeSet<OsString>,
    cutoff: Time,
    summary: &mut AppPartialCacheSummary,
) {
    if is_link(entry) || !is_directory {
        summary.expired_or_invalid_entries.push(entry.to_path_buf());
        return;
    }
    let part_file = entry.join(PARTIAL_PAYLOAD_FILE_NAME);
    if is_link(&part_file) {
        summary.expired_or_invalid_entries.push(entry.to_path_buf());
        return;
    }
    let entry_name = base_name(entry);
    if let Some(info) = get_file_info(&part_file) {
        if info.is_directory || info.last_modified < cutoff {
            summary.expired_or_invalid_entries.push(entry.to_path_buf());
        } else if let Some(target) = download_targets.get(&entry_name) {
            if info.size > 0 {
                summary.reusable_bytes = clamp_add(summary.reusable_bytes, info.size.min(*target));
            }
        } else if !protected_hashes.contains(&entry_name) && info.size > 0 {
            summary.other_fresh_entries.push(OtherFreshEntry {
                path: entry.to_path_buf(),
                bytes: info.size,
                last_modified: info.last_modified,
            });
            summary.other_fresh_bytes = clamp_add(summary.other_fresh_bytes, info.size);
        }
        return;
    }
    match get_file_info(entry) {
        Some(dir_info) if dir_info.last_modified >= cutoff => {}
        _ => summary.expired_or_invalid_entries.push(entry.to_path_buf()),
    }
}

/// `InspectAppPartialCache`: lists the direct children of the app directory.
/// Links are listed but not followed. An unreadable directory gives an empty
/// summary.
fn inspect_app_partial_cache(
    app_dir: &Path,
    download_targets: &DownloadTargets,
    protected_hashes: &BTreeSet<OsString>,
    cutoff: Time,
) -> AppPartialCacheSummary {
    let mut summary = AppPartialCacheSummary::default();
    let Ok(entries) = fs::read_dir(app_dir) else {
        return summary;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // A symbolic link is not a directory, as in `FileEnumerator` with
        // `SHOW_SYM_LINKS`.
        let is_directory = fs::symlink_metadata(&path)
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false);
        classify_app_partial_entry(
            &path,
            is_directory,
            download_targets,
            protected_hashes,
            cutoff,
            &mut summary,
        );
    }
    summary
}

/// `SelectOldestEntriesForGap`: the oldest entries, by modification time and
/// then by path, until their bytes reach the remaining gap.
fn select_oldest_entries_for_gap(
    mut entries: Vec<OtherFreshEntry>,
    remaining_gap: i64,
) -> Vec<PathBuf> {
    entries.sort_by(|a, b| {
        a.last_modified
            .cmp(&b.last_modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut selected = Vec::new();
    let mut selected_bytes: i64 = 0;
    for entry in entries {
        if entry.bytes <= 0 {
            continue;
        }
        selected_bytes = clamp_add(selected_bytes, entry.bytes);
        selected.push(entry.path);
        if selected_bytes >= remaining_gap {
            break;
        }
    }
    selected
}

/// `DeletePartialEntries`. A failure is only logged in C++, so it is ignored.
fn delete_partial_entries(entries: &[PathBuf]) {
    for entry in entries {
        if is_link(entry) {
            let _ = delete_file(entry);
        } else {
            let _ = delete_path_recursively(entry);
        }
    }
}

/// `DeleteAndRemeasure`: returns (temp space, cache space) after the deletion,
/// or `None` if either measurement fails.
fn delete_and_remeasure(
    entries: &[PathBuf],
    get_available_space: &dyn Fn(&Path) -> i64,
    temp_dir: &Path,
    partial_root: &Path,
) -> Option<(i64, i64)> {
    delete_partial_entries(entries);
    let post_cache = get_available_space(partial_root);
    if post_cache < 0 {
        return None;
    }
    let post_temp = get_available_space(temp_dir);
    if post_temp < 0 {
        return None;
    }
    Some((post_temp, post_cache))
}

/// `ResolveReclaimContext`. `None` if the partial directories are missing,
/// linked, or cannot be measured.
fn resolve_reclaim_context(
    primitives: &dyn Primitives,
    get_available_space: &dyn Fn(&Path) -> i64,
    are_same_volume: &dyn Fn(&Path, &Path) -> Option<bool>,
    temp_dir: &Path,
    download_cache_root: &Path,
    id: &str,
) -> Option<ReclaimContext> {
    let partial_root = download_cache_root.join(URL_FETCHER_PARTIAL_DIR);
    if is_link(&partial_root) || !directory_exists(&partial_root) {
        return None;
    }
    let cache_available_bytes = get_available_space(&partial_root);
    if cache_available_bytes < 0 {
        return None;
    }
    let app_dir = get_partial_download_app_dir(primitives, download_cache_root, id);
    if app_dir.as_os_str().is_empty() || is_link(&app_dir) || !directory_exists(&app_dir) {
        return None;
    }
    Some(ReclaimContext {
        same_volume: are_same_volume(temp_dir, &partial_root),
        partial_root,
        app_dir,
        cache_available_bytes,
    })
}

/// `ReclaimOtherHashEntries`.
#[allow(clippy::too_many_arguments)]
fn reclaim_other_hash_entries(
    get_available_space: &dyn Fn(&Path) -> i64,
    temp_dir: &Path,
    partial_root: &Path,
    summary: AppPartialCacheSummary,
    same_volume: Option<bool>,
    available_bytes: i64,
    cache_available_bytes: i64,
    effective_required_bytes: i64,
) -> SpaceCheckResult {
    let temp_short = available_bytes < effective_required_bytes;
    if temp_short && !same_volume.unwrap_or(false) {
        return SpaceCheckResult {
            available_bytes: available_bytes.min(cache_available_bytes),
            required_bytes: effective_required_bytes,
        };
    }
    let remaining_gap = effective_required_bytes
        - if temp_short {
            available_bytes.min(cache_available_bytes)
        } else {
            cache_available_bytes
        };
    if remaining_gap > 0
        && !summary.other_fresh_entries.is_empty()
        && summary.other_fresh_bytes >= remaining_gap
    {
        let entries_to_delete =
            select_oldest_entries_for_gap(summary.other_fresh_entries, remaining_gap);
        if !entries_to_delete.is_empty() {
            return match delete_and_remeasure(
                &entries_to_delete,
                get_available_space,
                temp_dir,
                partial_root,
            ) {
                None => SpaceCheckResult {
                    available_bytes: -1,
                    required_bytes: effective_required_bytes,
                },
                Some((post_temp, post_cache)) => SpaceCheckResult {
                    available_bytes: post_temp.min(post_cache),
                    required_bytes: effective_required_bytes,
                },
            };
        }
    }
    SpaceCheckResult {
        available_bytes: available_bytes.min(cache_available_bytes),
        required_bytes: effective_required_bytes,
    }
}

/// `ReclaimAppPartialSpace`.
#[allow(clippy::too_many_arguments)]
fn reclaim_app_partial_space(
    get_available_space: &dyn Fn(&Path) -> i64,
    temp_dir: &Path,
    context: &ReclaimContext,
    summary: AppPartialCacheSummary,
    mut available_bytes: i64,
    effective_required_bytes: i64,
) -> SpaceCheckResult {
    let mut cache_available_bytes = context.cache_available_bytes;
    let mut same_volume = context.same_volume;
    if !summary.expired_or_invalid_entries.is_empty() {
        let Some((post_temp, post_cache)) = delete_and_remeasure(
            &summary.expired_or_invalid_entries,
            get_available_space,
            temp_dir,
            &context.partial_root,
        ) else {
            return SpaceCheckResult {
                available_bytes: -1,
                required_bytes: effective_required_bytes,
            };
        };
        if post_temp >= effective_required_bytes && post_cache >= effective_required_bytes {
            return SpaceCheckResult {
                available_bytes: post_temp.min(post_cache),
                required_bytes: effective_required_bytes,
            };
        }
        if post_cache > cache_available_bytes && post_temp <= available_bytes {
            same_volume = Some(false);
        } else if same_volume.is_none()
            && post_cache > cache_available_bytes
            && post_temp > available_bytes
        {
            same_volume = Some(true);
        }
        available_bytes = post_temp;
        cache_available_bytes = post_cache;
    }
    reclaim_other_hash_entries(
        get_available_space,
        temp_dir,
        &context.partial_root,
        summary,
        same_volume,
        available_bytes,
        cache_available_bytes,
        effective_required_bytes,
    )
}

/// The inputs of [`check_and_reclaim_disk_space`] that the C++ passes by value.
struct SpaceCheckInputs<'a> {
    get_available_space: &'a dyn Fn(&Path) -> i64,
    are_same_volume: &'a dyn Fn(&Path, &Path) -> Option<bool>,
    required_bytes: i64,
    download_targets: DownloadTargets,
    protected_download_hashes: Vec<String>,
    download_cache_root: Option<PathBuf>,
    id: &'a str,
}

/// `CheckAndReclaimDiskSpace`.
fn check_and_reclaim_disk_space(
    primitives: &dyn Primitives,
    inputs: &SpaceCheckInputs<'_>,
) -> SpaceCheckResult {
    let required_bytes = inputs.required_bytes;
    let Some(temp_dir) = get_temp_directory() else {
        return SpaceCheckResult {
            available_bytes: 0,
            required_bytes,
        };
    };
    let available_bytes = (inputs.get_available_space)(&temp_dir);
    let root = match &inputs.download_cache_root {
        Some(root) if !root.as_os_str().is_empty() && !inputs.id.is_empty() => root,
        _ => {
            return SpaceCheckResult {
                available_bytes,
                required_bytes,
            }
        }
    };
    if available_bytes < 0 || available_bytes >= required_bytes {
        return SpaceCheckResult {
            available_bytes,
            required_bytes,
        };
    }
    let Some(context) = resolve_reclaim_context(
        primitives,
        inputs.get_available_space,
        inputs.are_same_volume,
        &temp_dir,
        root,
        inputs.id,
    ) else {
        return SpaceCheckResult {
            available_bytes,
            required_bytes,
        };
    };
    let protected_hashes = collect_protected_hashes(
        primitives,
        &inputs.download_targets,
        &inputs.protected_download_hashes,
        root,
        inputs.id,
    );
    let cutoff = SystemClock.now() - PARTIAL_DOWNLOAD_TTL;
    let summary = inspect_app_partial_cache(
        &context.app_dir,
        &inputs.download_targets,
        &protected_hashes,
        cutoff,
    );
    let effective_required_bytes = required_bytes - summary.reusable_bytes.min(required_bytes);
    if context.cache_available_bytes >= effective_required_bytes {
        return SpaceCheckResult {
            available_bytes,
            required_bytes: effective_required_bytes,
        };
    }
    reclaim_app_partial_space(
        inputs.get_available_space,
        &temp_dir,
        &context,
        summary,
        available_bytes,
        effective_required_bytes,
    )
}

/// `SpaceCheckOperation`.
///
/// Measures the disk space for `pipeline` and, if it is short, deletes expired
/// and older partial downloads. Then the reply goes to `queue`: if the space is
/// still short, `event_adder` gets a download event with `DISK_FULL` and
/// `callback` gets that error. Otherwise `callback` gets `path`.
///
/// `download_cache_root` of `None` (or an empty path) and an empty `id` skip the
/// cleanup. `protected_download_hashes` is cleared if the feature
/// `UrlFetcherPartialDownloadResume` is off.
#[allow(clippy::too_many_arguments)]
pub fn space_check_operation(
    primitives: &dyn Primitives,
    features: &FeatureList,
    queue: &TaskQueue,
    pipeline: &Pipeline,
    get_available_space: Rc<dyn Fn(&Path) -> i64>,
    are_same_volume: Rc<AreSameVolume>,
    event_adder: Rc<dyn Fn(Dict)>,
    id: &str,
    download_cache_root: Option<PathBuf>,
    mut protected_download_hashes: Vec<String>,
    path: &Path,
    callback: Box<dyn FnOnce(Result<PathBuf, CategorizedError>)>,
) -> Box<dyn FnOnce()> {
    let download_targets = if features.is_enabled(&URL_FETCHER_PARTIAL_DOWNLOAD_RESUME) {
        collect_download_targets(primitives, pipeline, download_cache_root.as_deref(), id)
    } else {
        protected_download_hashes.clear();
        DownloadTargets::new()
    };
    let required_bytes = calculate_required_disk_space(pipeline);
    let result = check_and_reclaim_disk_space(
        primitives,
        &SpaceCheckInputs {
            get_available_space: get_available_space.as_ref(),
            are_same_volume: are_same_volume.as_ref(),
            required_bytes,
            download_targets,
            protected_download_hashes,
            download_cache_root,
            id,
        },
    );
    let reply_queue = queue.clone();
    let path = path.to_path_buf();
    queue.post(move || {
        if result.available_bytes < result.required_bytes {
            event_adder(make_simple_operation_event(
                &CategorizedError {
                    category: ErrorCategory::Download,
                    code: CrxDownloaderError::DiskFull as i32,
                    extra: 0,
                },
                EVENT_DOWNLOAD,
            ));
            reply_queue.post(move || {
                callback(Err(CategorizedError {
                    category: ErrorCategory::Download,
                    code: CrxDownloaderError::DiskFull as i32,
                    extra: 0,
                }))
            });
            return;
        }
        reply_queue.post(move || callback(Ok(path)));
    });
    Box::new(|| {})
}

#[cfg(test)]
mod tests;
