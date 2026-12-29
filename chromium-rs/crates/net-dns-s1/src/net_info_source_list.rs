// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/base/net_info_source_list.h: the names of the NetInfo sources
//! written to NetLog JSON files.

pub const NET_INFO_PROXY_SETTINGS: &str = "proxySettings";
pub const NET_INFO_BAD_PROXIES: &str = "badProxies";
pub const NET_INFO_HOST_RESOLVER: &str = "hostResolverInfo";
pub const NET_INFO_DOH_PROVIDERS_DISABLED_DUE_TO_FEATURE: &str = "dohProvidersDisabledDueToFeature";
pub const NET_INFO_SOCKET_POOL: &str = "socketPoolInfo";
pub const NET_INFO_HTTP_STREAM_POOL: &str = "httpStreamPoolInfo";
pub const NET_INFO_QUIC: &str = "quicInfo";
pub const NET_INFO_SPDY_SESSIONS: &str = "spdySessionInfo";
pub const NET_INFO_SPDY_STATUS: &str = "spdyStatus";
pub const NET_INFO_ALT_SVC_MAPPINGS: &str = "altSvcMappings";
pub const NET_INFO_HTTP_CACHE: &str = "httpCacheInfo";
pub const NET_INFO_REPORTING: &str = "reportingInfo";
pub const NET_INFO_FIELD_TRIALS: &str = "activeFieldTrialGroups";
