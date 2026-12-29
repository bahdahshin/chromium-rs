// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/crash_reporter_client.h` and `.cc`.
//!
//! The embedder implements `CrashReporterClient`. The defaults are the C++
//! defaults for Linux and ChromeOS. The Windows and Android methods are left
//! out. Paths are `PathBuf`, which keeps the bytes of a path as the C++
//! `base::FilePath` does on Linux.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;

/// The capacity of each text field of `ProductInfo`, including the NUL byte.
const PRODUCT_INFO_FIELD_SIZE: usize = 128;

/// The upload URL that a Google Chrome official build uses by default. Only
/// used when `GOOGLE_CHROME_BRANDING_AND_OFFICIAL_BUILD` is true.
pub const GOOGLE_CHROME_UPLOAD_URL: &str = "https://clients2.google.com/cr/report";

/// Whether the build has Google Chrome branding and is an official build. This
/// port is built with Chromium branding, so the default upload URL is empty.
pub const GOOGLE_CHROME_BRANDING_AND_OFFICIAL_BUILD: bool = false;

/// Product information that is passed across module boundaries without
/// allocating. Each field holds up to 127 bytes, followed by a NUL byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProductInfo {
    product_name: [u8; PRODUCT_INFO_FIELD_SIZE],
    version: [u8; PRODUCT_INFO_FIELD_SIZE],
    channel: [u8; PRODUCT_INFO_FIELD_SIZE],
}

impl Default for ProductInfo {
    fn default() -> Self {
        Self {
            product_name: [0; PRODUCT_INFO_FIELD_SIZE],
            version: [0; PRODUCT_INFO_FIELD_SIZE],
            channel: [0; PRODUCT_INFO_FIELD_SIZE],
        }
    }
}

/// Copies `src` into `dst` like `base::strlcpy`: at most `dst.len() - 1` bytes
/// are copied, and the rest of `dst` stays zero, so the result is NUL
/// terminated.
fn copy_truncated(dst: &mut [u8; PRODUCT_INFO_FIELD_SIZE], src: &[u8]) {
    *dst = [0; PRODUCT_INFO_FIELD_SIZE];
    let count = src.len().min(PRODUCT_INFO_FIELD_SIZE - 1);
    for (dst_byte, src_byte) in dst.iter_mut().zip(src.iter()).take(count) {
        *dst_byte = *src_byte;
    }
}

/// The text of a NUL-terminated field: the bytes before the first NUL, as the
/// C++ `std::string_view` built from a `char` array has it.
fn field_text(field: &[u8; PRODUCT_INFO_FIELD_SIZE]) -> &[u8] {
    field.split(|&byte| byte == 0).next().unwrap_or(&[])
}

impl ProductInfo {
    /// Creates product information. Each value is truncated to 127 bytes.
    pub fn new(product_name: &[u8], version: &[u8], channel: &[u8]) -> Self {
        let mut info = Self::default();
        copy_truncated(&mut info.product_name, product_name);
        copy_truncated(&mut info.version, version);
        copy_truncated(&mut info.channel, channel);
        info
    }

    pub fn product_name(&self) -> &[u8] {
        field_text(&self.product_name)
    }

    pub fn version(&self) -> &[u8] {
        field_text(&self.version)
    }

    pub fn channel(&self) -> &[u8] {
        field_text(&self.channel)
    }
}

/// The interface that the embedder implements. Each method has the default
/// that the C++ class has.
pub trait CrashReporterClient: Send + Sync {
    /// Sets the crash reporting client ID, a unique identifier for the client
    /// that sends crash reports. After it is set, it should not change.
    /// `client_guid` is a full GUID or a GUID with its dashes removed.
    ///
    /// With Crashpad (every platform except CastOS) this is the responsibility
    /// of Crashpad, and the client cannot set it directly.
    fn set_crash_reporter_client_id_from_guid(&self, _client_guid: &str) {}

    /// Returns true if larger crash dumps should be dumped.
    fn get_should_dump_larger_dumps(&self) -> bool {
        false
    }

    fn get_reporter_log_filename(&self) -> PathBuf {
        PathBuf::new()
    }

    /// Custom crash minidump handler, called after the minidump is generated.
    /// Returns true if the minidump is handled. Otherwise returns false, to
    /// fall back to the default handler.
    ///
    /// WARNING: this handler runs in a compromised context. It may not call
    /// into libc nor allocate memory normally.
    fn handle_crash_dump(&self, _crashdump_filename: &Path, _crash_pid: u64) -> bool {
        false
    }

    /// The location where minidump files should be written. Returns true if
    /// `crash_dir` was set.
    fn get_crash_dump_location(&self, _crash_dir: &mut PathBuf) -> bool {
        false
    }

    /// The location where metrics files should be written. Returns true if
    /// `metrics_dir` was set.
    fn get_crash_metrics_location(&self, _metrics_dir: &mut PathBuf) -> bool {
        false
    }

    /// Sets the product info (product name, version, etc.) to include in the
    /// crash report.
    fn get_product_info(&self, _product_info: &mut ProductInfo) {}

    /// Returns true if running in unattended mode (for automated testing).
    fn is_running_unattended(&self) -> bool {
        true
    }

    /// Returns true if the user has given consent to collect stats.
    fn get_collect_stats_consent(&self) -> bool {
        false
    }

    /// Returns true if the client is in the chosen sample that reports stats
    /// and crashes. By default clients do no sampling, so everything is in the
    /// sample.
    fn get_collect_stats_in_sample(&self) -> bool {
        true
    }

    /// Returns true if crash reporting is enforced by management policies. In
    /// that case `breakpad_enabled` is set to the value the policy enforces.
    fn reporting_is_enforced_by_policy(&self, _breakpad_enabled: &mut bool) -> bool {
        false
    }

    /// Configures sanitization of crash dumps.
    ///
    /// `allowed_annotations` is None if all annotations are allowed, or the
    /// list of allowed annotation names. `target_module` is an address inside
    /// the module to target, or None. Crash dumps are not produced when the
    /// crashing thread's stack and program counter do not reference the target
    /// module. `sanitize_stacks` is true if stacks should be sanitized for
    /// possible PII.
    fn get_sanitization_information(
        &self,
        allowed_annotations: &mut Option<Vec<Vec<u8>>>,
        target_module: &mut Option<usize>,
        sanitize_stacks: &mut bool,
    ) {
        *allowed_annotations = None;
        *target_module = None;
        *sanitize_stacks = false;
    }

    /// Returns the URL target for crash report uploads.
    fn get_upload_url(&self) -> String {
        if GOOGLE_CHROME_BRANDING_AND_OFFICIAL_BUILD {
            GOOGLE_CHROME_UPLOAD_URL.to_string()
        } else {
            String::new()
        }
    }

    /// Returns true (the default) if the handler should rate limit uploads.
    fn should_rate_limit_uploads(&self) -> bool {
        true
    }

    /// Returns true (the default) if the handler should gzip-compress uploads.
    fn should_compress_uploads(&self) -> bool {
        true
    }

    /// Returns process-wide annotations to pass to the Crashpad handler, in
    /// addition to the default ones. An entry with the same key replaces the
    /// default. The default is an empty map.
    fn get_extra_process_annotations(&self) -> BTreeMap<Vec<u8>, Vec<u8>> {
        BTreeMap::new()
    }

    /// Returns true to make a crash reporter that monitors itself for its own
    /// crashes do so even if that is expensive. The default is false.
    fn should_monitor_crash_handler_expensively(&self) -> bool {
        false
    }

    /// Returns true if Breakpad should run in the given process type (only used
    /// on CastOS).
    fn enable_breakpad_for_process(&self, _process_type: &str) -> bool {
        false
    }

    /// Returns read-only shared memory regions that contain user streams. The
    /// streams are extracted on a crash and attached to the minidump. Each
    /// region has the layout of `shared_memory_user_stream.rs`.
    fn get_user_stream_shared_memory_regions(&self) -> Vec<UnsafeSharedMemoryRegion> {
        Vec::new()
    }

    /// Writes `data` into the stream of `user_stream_type` among the regions of
    /// `get_user_stream_shared_memory_regions()`. Returns false if there is no
    /// such stream. The default does nothing and returns false.
    fn write_user_stream_data(&self, _user_stream_type: u32, _data: &[u8]) -> bool {
        false
    }
}

/// The client set with `set_crash_reporter_client()`. The C++ code keeps a raw
/// pointer that the embedder must keep alive. Here the client is shared.
static CLIENT: Mutex<Option<Arc<dyn CrashReporterClient>>> = Mutex::new(None);

/// Sets the client. It should be set early, before any crash reporter code runs.
pub fn set_crash_reporter_client(client: Option<Arc<dyn CrashReporterClient>>) {
    let previous = match CLIENT.lock() {
        Ok(mut slot) => std::mem::replace(&mut *slot, client),
        Err(poisoned) => std::mem::replace(&mut *poisoned.into_inner(), client),
    };
    // Dropping the previous client can run code, so it is dropped unlocked.
    drop(previous);
}

/// Returns the client, or None if none was set. The C++ DCHECKs that one is
/// set, and returns null in release builds.
pub fn get_crash_reporter_client() -> Option<Arc<dyn CrashReporterClient>> {
    match CLIENT.lock() {
        Ok(slot) => slot.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DefaultClient;

    impl CrashReporterClient for DefaultClient {}

    #[test]
    fn product_info_default_is_empty() {
        let info = ProductInfo::default();
        assert!(info.product_name().is_empty());
        assert!(info.version().is_empty());
        assert!(info.channel().is_empty());
    }

    #[test]
    fn product_info_keeps_values() {
        let info = ProductInfo::new(b"Chrome", b"1.2.3.4", b"stable");
        assert_eq!(info.product_name(), b"Chrome");
        assert_eq!(info.version(), b"1.2.3.4");
        assert_eq!(info.channel(), b"stable");
    }

    #[test]
    fn product_info_truncates_to_127_bytes() {
        let long = vec![b'x'; 300];
        let info = ProductInfo::new(&long, b"", b"");
        assert_eq!(info.product_name().len(), 127);
        assert_eq!(info.product_name(), &long[..127]);
        assert!(info.version().is_empty());
    }

    #[test]
    fn product_info_text_stops_at_first_nul() {
        let info = ProductInfo::new(b"a\0b", b"", b"");
        assert_eq!(info.product_name(), b"a");
    }

    #[test]
    fn product_info_copy_is_equal() {
        let info = ProductInfo::new(b"Chrome", b"1", b"dev");
        let copied = info;
        assert_eq!(copied, info);
    }

    #[test]
    fn defaults_match_cpp() {
        let client = DefaultClient;
        assert!(client.is_running_unattended());
        assert!(!client.get_collect_stats_consent());
        assert!(client.get_collect_stats_in_sample());
        assert!(client.should_rate_limit_uploads());
        assert!(client.should_compress_uploads());
        assert!(!client.should_monitor_crash_handler_expensively());
        assert!(!client.get_should_dump_larger_dumps());
        assert!(!client.enable_breakpad_for_process("renderer"));
        assert!(!client.write_user_stream_data(1, &[1, 2]));
        assert!(client.get_user_stream_shared_memory_regions().is_empty());
        assert!(client.get_extra_process_annotations().is_empty());
        assert!(client.get_reporter_log_filename().as_os_str().is_empty());
        assert!(!client.handle_crash_dump(Path::new("/tmp/x.dmp"), 42));
        assert_eq!(client.get_upload_url(), "");
    }

    #[test]
    fn default_location_and_policy_outputs() {
        let client = DefaultClient;
        let mut dir = PathBuf::from("unchanged");
        assert!(!client.get_crash_dump_location(&mut dir));
        assert!(!client.get_crash_metrics_location(&mut dir));
        assert_eq!(dir, PathBuf::from("unchanged"));
        let mut enabled = true;
        assert!(!client.reporting_is_enforced_by_policy(&mut enabled));
        assert!(enabled);
    }

    #[test]
    fn default_sanitization_is_off() {
        let client = DefaultClient;
        let mut annotations = Some(vec![b"x".to_vec()]);
        let mut module = Some(5usize);
        let mut sanitize = true;
        client.get_sanitization_information(&mut annotations, &mut module, &mut sanitize);
        assert_eq!(annotations, None);
        assert_eq!(module, None);
        assert!(!sanitize);
    }

    #[test]
    fn default_product_info_is_not_changed() {
        let client = DefaultClient;
        let mut info = ProductInfo::new(b"Chrome", b"", b"");
        client.get_product_info(&mut info);
        assert_eq!(info.product_name(), b"Chrome");
    }

    #[test]
    fn set_and_get_client() {
        set_crash_reporter_client(Some(Arc::new(DefaultClient)));
        assert!(get_crash_reporter_client().is_some());
        set_crash_reporter_client(None);
        assert!(get_crash_reporter_client().is_none());
    }
}
