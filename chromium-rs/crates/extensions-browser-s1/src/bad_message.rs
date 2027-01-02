// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/bad_message.{h,cc}`: terminating a renderer
//! process that sent a malformed IPC message, with a histogram of the reason.
//!
//! The C++ `ReceivedBadMessage` takes a `RenderProcessHost*` or a render process
//! id. Here the first is [`received_bad_message`], which takes any
//! [`BadMessageTarget`] (every `RenderProcessHost` is one). The second is
//! [`received_bad_message_by_id`], which looks the host up through a
//! [`RenderProcessHostRegistry`]. The histogram samples go to the
//! [`Histograms`] that the caller passes in.
//!
//! The crash key of the C++ is set for the duration of the call, in a
//! thread-local store, and it can be read back with [`crash_key_value`].
//! `LOG(ERROR)` is written to standard error as one line, without the Chromium
//! log prefix.

use chromium_base::metrics::Histograms;
use content_public_s3::render_process_host::{CrashReportMode, RenderProcessHost};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The browser process often chooses to terminate a renderer if it receives a bad
/// IPC message. The reasons are tracked for metrics.
///
/// Do not remove or reorder the entries. Add new entries at the end. Items may be
/// renamed but the values are never changed: the histograms depend on them.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BadMessageReason {
    EogBadOrigin = 0,
    EvgBadOrigin = 1,
    BhBlobNotOwned = 2,
    EhBadEventId = 3,
    AvgBadInstId = 4,
    AvgBadExtId = 5,
    ObsoleteAvgNullAvg = 6,
    EfdBadMessage = 8,
    EfdBadMessageWorker = 9,
    WvgPartitionIdNotUtf8 = 10,
    EswmfBadEventAck = 11,
    MhvgInvalidPluginFrameId = 12,
    EmfInvalidChannelSourceType = 13,
    EmfNoExtensionIdForExtensionSource = 14,
    EmfInvalidExtensionIdForExtensionSource = 15,
    EmfInvalidExtensionIdForContentScript = 16,
    EmfInvalidExtensionIdForWorkerContext = 17,
    AwciInvalidCallFromNotPrimaryMainFrame = 19,
    EfdInvalidExtensionIdForProcess = 20,
    EmfNonExtensionSenderFrame = 22,
    EmfNonExtensionSenderNativeHost = 23,
    EmfInvalidSourceUrl = 24,
    EmfInvalidOpenChannelToExtensionFromNativeHost = 26,
    EmfInvalidExtensionIdForWebPage = 27,
    EmfInvalidExtensionIdForUserScript = 28,
    EmfInvalidExternalExtensionIdForUserScript = 29,
    EmfInvalidOpenChannelToNativeAppFromNativeHost = 30,
    EfhNoBackgroundHostForFrame = 31,
    LegacyIpcMismatch = 32,
    ErSwInvalidLazyBackgroundParam = 33,
    SwhBadWorkerThreadId = 34,
    ErInvalidExtensionIdForProcess = 35,
    CefhInvalidExtensionIdForScriptInjectRequest = 36,
    SwhInvalidServiceWorkerScope = 37,
    EmfInvalidMessageFromSandboxedProcess = 38,
    WraInvalidExtensionIdForProcess = 39,
    WraInvalidListenerRegistration = 40,
    WerUnexpectedEventHandlingDone = 41,
    WerInvalidExtensionId = 42,
    AerInvalidProcessForAutomationBinding = 43,
    MsEmptyAndroidCertificatesForPackedExtension = 44,
    EmfInvalidChannelType = 45,
    EmfNonOpenerPortId = 46,
    BadMessageMax = 47,
}

/// The UMA histogram of the reasons, `Stability.BadMessageTerminated.Extensions`.
pub const BAD_MESSAGE_TERMINATED_HISTOGRAM: &str = "Stability.BadMessageTerminated.Extensions";
/// The name of the crash key that holds the reason, `extension_bad_message_reason`.
pub const BAD_MESSAGE_CRASH_KEY_NAME: &str = "extension_bad_message_reason";
/// The largest length of a crash key value, in bytes (`CrashKeySize::Size64`).
pub const BAD_MESSAGE_CRASH_KEY_MAX_BYTES: usize = 64;

/// Anything that a bad IPC message can terminate: a `RenderProcessHost`.
pub trait BadMessageTarget {
    /// `RenderProcessHost::ShutdownForBadMessage`.
    fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode);
}

impl<T: RenderProcessHost + ?Sized> BadMessageTarget for T {
    fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode) {
        RenderProcessHost::shutdown_for_bad_message(self, crash_report_mode);
    }
}

/// `RenderProcessHost::FromID`: the lookup of a render process by its id.
pub trait RenderProcessHostRegistry {
    /// The host type that the lookup returns.
    type Host: BadMessageTarget + ?Sized;
    /// Returns the host with `render_process_id`, or `None` when the render
    /// process was already terminated.
    fn find_by_id(&self, render_process_id: i32) -> Option<&Self::Host>;
}

thread_local! {
    static CRASH_KEYS: RefCell<BTreeMap<&'static str, String>> = const { RefCell::new(BTreeMap::new()) };
}

/// The value of the crash key `name` on this thread, if one is set.
pub fn crash_key_value(name: &str) -> Option<String> {
    CRASH_KEYS.with(|keys| keys.borrow().get(name).cloned())
}

/// `base::debug::ScopedCrashKeyString`: sets a crash key for the lifetime of
/// the guard, and clears it when the guard is dropped.
struct ScopedCrashKeyString {
    name: &'static str,
}

impl ScopedCrashKeyString {
    fn new(name: &'static str, value: &str) -> Self {
        let mut end = value.len().min(BAD_MESSAGE_CRASH_KEY_MAX_BYTES);
        while !value.is_char_boundary(end) {
            end -= 1;
        }
        let truncated = value.get(..end).unwrap_or_default().to_owned();
        CRASH_KEYS.with(|keys| keys.borrow_mut().insert(name, truncated));
        Self { name }
    }
}

impl Drop for ScopedCrashKeyString {
    fn drop(&mut self) {
        CRASH_KEYS.with(|keys| keys.borrow_mut().remove(self.name));
    }
}

/// `GetBadMessageCrashKey`: the name of the crash key. The C++ allocates the key
/// once, and the Rust name is the same for every call.
pub fn get_bad_message_crash_key() -> &'static str {
    BAD_MESSAGE_CRASH_KEY_NAME
}

/// `LogBadMessage`: writes the reason to standard error, and records it in the
/// UMA histogram.
fn log_bad_message(histograms: &Histograms, reason: BadMessageReason) {
    eprintln!(
        "Terminating extension renderer for bad IPC message, reason {}",
        reason as i32
    );
    histograms.record(BAD_MESSAGE_TERMINATED_HISTOGRAM, i64::from(reason as i32));
}

/// `ReceivedBadMessage(content::RenderProcessHost*, reason)`. Called when the
/// browser receives a bad IPC message from a normal or an extension renderer.
/// Logs the event, records a histogram metric for the `reason`, and terminates
/// the process of `host`.
pub fn received_bad_message<H: BadMessageTarget + ?Sized>(
    histograms: &Histograms,
    host: &H,
    reason: BadMessageReason,
) {
    let _crash_key =
        ScopedCrashKeyString::new(get_bad_message_crash_key(), &(reason as i32).to_string());
    log_bad_message(histograms, reason);
    host.shutdown_for_bad_message(CrashReportMode::GenerateCrashDump);
}

/// `ReceivedBadMessage(int render_process_id, reason)`. Non-existent render
/// process ids are ignored.
pub fn received_bad_message_by_id<R: RenderProcessHostRegistry + ?Sized>(
    histograms: &Histograms,
    registry: &R,
    render_process_id: i32,
    reason: BadMessageReason,
) {
    // The render process was already terminated.
    let Some(host) = registry.find_by_id(render_process_id) else {
        return;
    };
    received_bad_message(histograms, host, reason);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A render process that records what it is asked to do, and the crash key
    /// value at that moment.
    #[derive(Default)]
    struct FakeHost {
        shutdowns: RefCell<Vec<(CrashReportMode, Option<String>)>>,
    }

    impl BadMessageTarget for FakeHost {
        fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode) {
            let key = crash_key_value(BAD_MESSAGE_CRASH_KEY_NAME);
            self.shutdowns.borrow_mut().push((crash_report_mode, key));
        }
    }

    /// Only the render process 7 exists.
    struct FakeRegistry {
        host: FakeHost,
    }

    impl RenderProcessHostRegistry for FakeRegistry {
        type Host = FakeHost;
        fn find_by_id(&self, render_process_id: i32) -> Option<&FakeHost> {
            (render_process_id == 7).then_some(&self.host)
        }
    }

    #[test]
    fn reason_values_match_the_header() {
        assert_eq!(0, BadMessageReason::EogBadOrigin as i32);
        assert_eq!(2, BadMessageReason::BhBlobNotOwned as i32);
        assert_eq!(8, BadMessageReason::EfdBadMessage as i32);
        assert_eq!(46, BadMessageReason::EmfNonOpenerPortId as i32);
        assert_eq!(47, BadMessageReason::BadMessageMax as i32);
    }

    #[test]
    fn names_match_the_cc_file() {
        assert_eq!(
            "Stability.BadMessageTerminated.Extensions",
            BAD_MESSAGE_TERMINATED_HISTOGRAM
        );
        assert_eq!("extension_bad_message_reason", get_bad_message_crash_key());
    }

    #[test]
    fn received_bad_message_records_terminates_and_sets_the_crash_key() {
        let histograms = Histograms::default();
        let host = FakeHost::default();
        received_bad_message(&histograms, &host, BadMessageReason::EfdBadMessage);

        assert_eq!(
            vec![(CrashReportMode::GenerateCrashDump, Some("8".to_owned()))],
            *host.shutdowns.borrow()
        );
        assert_eq!(
            vec![8],
            histograms.samples(BAD_MESSAGE_TERMINATED_HISTOGRAM)
        );
        // The crash key is cleared when the call returns.
        assert_eq!(None, crash_key_value(BAD_MESSAGE_CRASH_KEY_NAME));
    }

    #[test]
    fn received_bad_message_by_id_ignores_a_missing_process() {
        let histograms = Histograms::default();
        let registry = FakeRegistry {
            host: FakeHost::default(),
        };
        received_bad_message_by_id(&histograms, &registry, 3, BadMessageReason::EhBadEventId);

        assert!(registry.host.shutdowns.borrow().is_empty());
        assert_eq!(0, histograms.total(BAD_MESSAGE_TERMINATED_HISTOGRAM));
    }

    #[test]
    fn received_bad_message_by_id_terminates_the_found_process() {
        let histograms = Histograms::default();
        let registry = FakeRegistry {
            host: FakeHost::default(),
        };
        received_bad_message_by_id(&histograms, &registry, 7, BadMessageReason::EhBadEventId);

        assert_eq!(
            vec![(CrashReportMode::GenerateCrashDump, Some("3".to_owned()))],
            *registry.host.shutdowns.borrow()
        );
        assert_eq!(1, histograms.count(BAD_MESSAGE_TERMINATED_HISTOGRAM, 3));
    }

    #[test]
    fn crash_key_value_is_cut_to_64_bytes_on_a_character_boundary() {
        // Each euro sign is 3 bytes. 21 of them are 63 bytes, and a 22nd would
        // make 66, so 21 are kept.
        let value = "€".repeat(30);
        let guard = ScopedCrashKeyString::new(BAD_MESSAGE_CRASH_KEY_NAME, &value);
        assert_eq!(
            Some("€".repeat(21)),
            crash_key_value(BAD_MESSAGE_CRASH_KEY_NAME)
        );
        drop(guard);
        assert_eq!(None, crash_key_value(BAD_MESSAGE_CRASH_KEY_NAME));
    }
}
