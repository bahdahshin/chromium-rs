// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/record_ontransfersizeupdate_utils.h`.

/// `network::OnTransferSizeUpdatedFrom`: the class that reports a transfer size
/// update. The values are as in C++.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OnTransferSizeUpdatedFrom {
    kCacheAliasSearchPrefetchURLLoader = 0,
    kCorsURLLoader = 1,
    kDelegatingURLLoaderClient = 2,
    kDownloadResponseHandler = 3,
    kDriveFsURLLoaderClient = 4,
    kEmptyURLLoaderClient = 5,
    kFakeEmbeddedWorkerInstanceClient = 6,
    kHeaderRewritingURLLoaderClient = 7,
    kInterceptedRequest = 8,
    kInterceptionJob = 9,
    kMimeSniffingURLLoader = 10,
    kMojoURLLoaderClient = 11,
    kNavigationBodyLoader = 12,
    kNavigationPreloadRequest = 13,
    kNavigationURLLoaderImpl = 14,
    kObjectNavigationFallbackBodyLoader = 15,
    kPrefetchProxyProxyingURLLoaderFactory = 16,
    kPrefetchURLLoader = 17,
    kPreloadURLLoaderClient = 18,
    kProxyingURLLoaderFactory = 19,
    kResultRecordingClient = 20,
    kServiceWorkerNewScriptFetcher = 21,
    kServiceWorkerSingleScriptUpdateChecker = 22,
    kSignedExchangeCertFetcher = 23,
    kSignedExchangeLoader = 24,
    kSignedExchangePrefetchHandler = 25,
    kSimpleURLLoaderImpl = 26,
    kStreamingSearchPrefetchURLLoader = 27,
    kThrottlingURLLoader = 28,
    kURLLoaderClientCheckedRemote = 29,
    kURLLoaderRelay = 30,
    kURLLoaderStatusMonitor = 31,
    kWebBundleURLLoaderClient = 32,
    kWebRequestProxyingURLLoaderFactory = 33,
    kWorkerMainScriptLoader = 34,
    kWorkerScriptFetcher = 35,
    kWorkerScriptLoader = 36,
    kServiceWorkerRaceNetworkRequest = 37,
}

#[allow(non_upper_case_globals)]
impl OnTransferSizeUpdatedFrom {
    /// `OnTransferSizeUpdatedFrom::kMaxValue`.
    pub const kMaxValue: Self = Self::kServiceWorkerRaceNetworkRequest;
}

/// `network::RecordOnTransferSizeUpdatedUMA`. The histogram is disabled in C++
/// for performance reasons, so the body is empty there too. The function is kept
/// as a diagnostic hook.
pub fn record_on_transfer_size_updated_uma(class_name: OnTransferSizeUpdatedFrom) {
    let _ = class_name;
}
