// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/back_forward_cache.h`.
//!
//! The static functions `DisableForRenderFrameHost` (two overloads),
//! `SetHadFormDataAssociated` and `IsBackForwardCacheFeatureEnabled` are not
//! ported: their bodies are not in this slice, and they need the
//! `RenderFrameHost` and `Page` types. See the crate documentation.

use chromium_base::time::TimeDelta;

/// `BackForwardCache::NotRestoredReason`. The numbers are the values that are
/// logged, so they must not change. Gaps are reasons that were removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NotRestoredReason {
    NotPrimaryMainFrame = 0,
    BackForwardCacheDisabled = 1,
    RelatedActiveContentsExist = 2,
    HttpStatusNotOk = 3,
    SchemeNotHttpOrHttps = 4,
    Loading = 5,
    BlocklistedFeatures = 7,
    DisableForRenderFrameHostCalled = 8,
    DomainNotAllowed = 9,
    HttpMethodNotGet = 10,
    SubframeIsNavigating = 11,
    Timeout = 12,
    CacheLimit = 13,
    JavaScriptExecution = 14,
    RendererProcessKilled = 15,
    RendererProcessCrashed = 16,
    ConflictingBrowsingInstance = 20,
    CacheFlushed = 21,
    ServiceWorkerVersionActivation = 22,
    SessionRestored = 23,
    Unknown = 24,
    ServiceWorkerPostMessage = 25,
    EnteredBackForwardCacheBeforeServiceWorkerHostAdded = 26,
    ServiceWorkerClaim = 30,
    IgnoreEventAndEvict = 31,
    HaveInnerContents = 32,
    TimeoutPuttingInCache = 33,
    BackForwardCacheDisabledByLowMemory = 34,
    BackForwardCacheDisabledByCommandLine = 35,
    NetworkRequestRedirected = 38,
    NetworkRequestTimeout = 39,
    NetworkExceedsBufferLimit = 40,
    NavigationCancelledWhileRestoring = 41,
    UserAgentOverrideDiffers = 43,
    NetworkRequestDatapipeDrainedAsBytesConsumer = 45,
    ForegroundCacheLimit = 46,
    BrowsingInstanceNotSwapped = 47,
    BackForwardCacheDisabledForDelegate = 48,
    UnloadHandlerExistsInMainFrame = 50,
    UnloadHandlerExistsInSubFrame = 51,
    ServiceWorkerUnregistration = 52,
    CacheControlNoStore = 53,
    CacheControlNoStoreCookieModified = 54,
    CacheControlNoStoreHttpOnlyCookieModified = 55,
    ErrorDocument = 58,
    CookieDisabled = 60,
    HttpAuthRequired = 61,
    CookieFlushed = 62,
    BroadcastChannelOnMessage = 63,
    WebViewSettingsChanged = 64,
    WebViewJavaScriptObjectChanged = 65,
    WebViewMessageListenerInjected = 66,
    WebViewSafeBrowsingAllowlistChanged = 67,
    WebViewDocumentStartJavascriptChanged = 68,
    CacheControlNoStoreDeviceBoundSessionTerminated = 69,
    CacheLimitPrunedOnModerateMemoryPressure = 70,
    CacheLimitPrunedOnCriticalMemoryPressure = 71,
    SharedWorkerMessage = 72,
    SharedWorkerWithNoActiveClient = 73,
    WebLocksContention = 74,
    ForwardCacheDisabled = 75,
    RfhEnforceInsecureNavigationsSet = 76,
    RfhEnforceInsecureRequestPolicy = 77,
    RfhHadStickyUserActivationBeforeNavigationChanged = 78,
    RfhUpdateAdFrameStatus = 79,
    RfhDidChangeName = 80,
    RfhDidChangeOpener = 81,
}

/// `BackForwardCache::kMinValue`.
pub const NOT_RESTORED_REASON_MIN_VALUE: NotRestoredReason = NotRestoredReason::NotPrimaryMainFrame;
/// `BackForwardCache::kMaxValue`.
pub const NOT_RESTORED_REASON_MAX_VALUE: NotRestoredReason = NotRestoredReason::RfhDidChangeOpener;

/// `BackForwardCache::DisabledSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DisabledSource {
    /// Reserved, because the previous approach used hashed strings.
    Legacy = 0,
    Testing = 1,
    Content = 2,
    Embedder = 3,
}

/// `BackForwardCache::DisabledReasonType`.
pub type DisabledReasonType = u16;

/// `BackForwardCache::kDisabledReasonTypeBits`.
pub const DISABLED_REASON_TYPE_BITS: u16 = 16;

/// `BackForwardCache::DisabledReason`. The description and the context are
/// kept, but they are ignored by `==` and the order, as in C++.
#[derive(Clone, Debug)]
pub struct DisabledReason {
    pub source: DisabledSource,
    pub id: DisabledReasonType,
    pub description: String,
    pub context: String,
    /// Report string used for the NotRestoredReasons API.
    pub report_string: String,
}

impl DisabledReason {
    /// `DisabledReason(source, id, description, context, report_string)`.
    pub fn new(
        source: DisabledSource,
        id: DisabledReasonType,
        description: String,
        context: String,
        report_string: String,
    ) -> Self {
        DisabledReason {
            source,
            id,
            description,
            context,
            report_string,
        }
    }
}

impl PartialEq for DisabledReason {
    /// `operator==`: compares the source and the ID only.
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.id == other.id
    }
}

impl Eq for DisabledReason {}

/// `BackForwardCache::DisableForTestingReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisableForTestingReason {
    /// The test has expectations that won't make sense if caching is enabled.
    TestRequiresNoCaching,
    /// Unload events never fire for documents that are put into the cache.
    TestUsesUnloadEvent,
    /// The test expects that same-site navigations do not change the
    /// `RenderFrameHost`, `RenderFrame` and `RenderWidget`.
    TestAssumesNoRenderFrameChange,
}

/// `content::BackForwardCache`: the interface of the back/forward cache.
pub trait BackForwardCache {
    /// `Flush()`: evicts all entries with reason `kCacheFlushed`.
    fn flush(&self);

    /// `Flush(NotRestoredReason)`: evicts all entries with `reason`.
    fn flush_with_reason(&self, reason: NotRestoredReason);

    /// `SetEmbedderSuppliedCacheSize`.
    fn set_embedder_supplied_cache_size(&self, cache_size: usize);

    /// `SetEmbedderSuppliedTimeToLive`.
    fn set_embedder_supplied_time_to_live(&self, time_to_live: TimeDelta);

    /// `SetEmbedderSuppliedCacheForwardEntriesAllowed`.
    fn set_embedder_supplied_cache_forward_entries_allowed(&self, allowed: bool);

    /// `DisableForTesting`.
    fn disable_for_testing(&self, reason: DisableForTestingReason);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason(id: u16, description: &str) -> DisabledReason {
        DisabledReason::new(
            DisabledSource::Content,
            id,
            description.to_owned(),
            String::new(),
            String::new(),
        )
    }

    #[test]
    fn not_restored_reason_values_are_logged_numbers() {
        assert_eq!(NOT_RESTORED_REASON_MIN_VALUE as u8, 0);
        assert_eq!(NOT_RESTORED_REASON_MAX_VALUE as u8, 81);
        assert_eq!(NotRestoredReason::CacheFlushed as u8, 21);
    }

    #[test]
    fn disabled_reason_equality_ignores_description() {
        assert_eq!(reason(5, "a"), reason(5, "b"));
        assert_ne!(reason(5, "a"), reason(6, "a"));
    }

    #[test]
    fn disabled_reason_bits() {
        assert_eq!(DISABLED_REASON_TYPE_BITS, 16);
    }
}
