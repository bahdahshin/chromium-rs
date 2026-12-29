// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/log/net_log_util.h` and `net/log/net_log_util.cc`.
//!
//! The functions read state of a URLRequestContext, which is not ported yet.
//! They take that state through the traits [`UrlRequestContext`] and
//! [`NetConstantsTables`], which the caller implements. The logic that builds
//! the dictionaries is ported here.

use std::cmp::Ordering;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use net_base_s2::address_family::AddressFamily;
use net_base_s2::load_flags::LOAD_FLAG_LIST;
use net_base_s2::net_error_list::NET_ERRORS;
use net_base_s2::net_errors::error_to_short_string;
use net_cert_s1::cert_verifier::{
    VERIFY_DISABLE_NETWORK_FETCHES, VERIFY_FLAGS_LAST, VERIFY_SXG_CT_REQUIREMENTS,
};
use net_dns_s1::dns_query_type::DNS_QUERY_TYPES;
use net_dns_s1::net_info_source_list::{
    NET_INFO_ALT_SVC_MAPPINGS, NET_INFO_DOH_PROVIDERS_DISABLED_DUE_TO_FEATURE,
    NET_INFO_FIELD_TRIALS, NET_INFO_HOST_RESOLVER, NET_INFO_HTTP_CACHE, NET_INFO_HTTP_STREAM_POOL,
    NET_INFO_QUIC, NET_INFO_REPORTING, NET_INFO_SOCKET_POOL, NET_INFO_SPDY_SESSIONS,
    NET_INFO_SPDY_STATUS,
};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s5::http_cache::{BackendHandle, HttpCache};
use net_log_s1::net_log::{NetLog, ThreadSafeObserver};
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_entry::NetLogEntry;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_values::net_log_number_value;
use net_ssl_s1::next_proto::{next_proto_to_string, NextProto};

/// `kLogFormatVersion`. Increment it when the loading code is no longer valid.
const LOG_FORMAT_VERSION: i32 = 1;

/// `NetConstantsRequestMode`: which constants `GetNetConstants` returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetConstantsRequestMode {
    /// Requests all constants including field trials. This is the default mode.
    #[default]
    Default,
    /// Requests only minimum constants. Used for tracing metadata.
    Tracing,
}

/// The offset between the Unix time and the time ticks, in milliseconds, as
/// `GetNetConstants` computes it from `Time::Now()` and `TimeTicks::Now()`.
pub fn tick_to_unix_time_offset_ms(clock: &dyn Clock) -> i64 {
    let time_since_epoch = clock.now() - Time::UNIX_EPOCH;
    let reference_time_ticks =
        clock.now_ticks() - TimeTicks::from_origin(TimeDelta::from_micros(0));
    (time_since_epoch - reference_time_ticks).in_millis()
}

/// `base::FieldTrialList::GetActiveFieldTrialGroups`: the active field trial
/// groups, as `(trial_name, group_name)` pairs.
pub trait FieldTrialGroups {
    /// The active field trial groups.
    fn active_field_trial_groups(&self) -> Vec<(String, String)>;
}

/// The tables from headers that no crate ports. The caller supplies them.
pub trait NetConstantsTables: FieldTrialGroups {
    /// The clock that gives `Time::Now()` and `TimeTicks::Now()`.
    fn clock(&self) -> &dyn Clock;

    /// `kLoadStateTable`: the `LOAD_STATE(label, value)` entries of
    /// `net/base/load_states_list.h`, as `(label, value)`.
    fn load_state_table(&self) -> Vec<(&'static str, i32)>;

    /// `kCertStatusFlags`: the `CERT_STATUS_FLAG(label, value)` entries of
    /// `net/cert/cert_status_flags_list.h`.
    fn cert_status_flags(&self) -> Vec<(&'static str, i32)>;

    /// The values of the `CertVerifyProc::VerifyFlags` constants, in the order
    /// of the C++ dictionary: `VERIFY_REV_CHECKING_ENABLED`,
    /// `VERIFY_REV_CHECKING_REQUIRED_LOCAL_ANCHORS`,
    /// `VERIFY_DISABLE_NETWORK_FETCHES` and `VERIFY_SXG_CT_REQUIREMENTS`.
    fn cert_verify_proc_flags(&self) -> [i32; 4];

    /// `CertVerifyProc::VERIFY_FLAGS_LAST`.
    fn cert_verify_proc_flags_last(&self) -> i32;

    /// `quic::QuicErrorCode` values from `QUIC_NO_ERROR` to below
    /// `QUIC_LAST_ERROR`, as `(QuicErrorCodeToString(error), error)`.
    fn quic_error_codes(&self) -> Vec<(String, i32)>;

    /// `quic::QuicRstStreamErrorCode` values from `QUIC_STREAM_NO_ERROR` to
    /// below `QUIC_STREAM_LAST_ERROR`, as `(QuicRstStreamErrorCodeToString(error), error)`.
    fn quic_rst_stream_error_codes(&self) -> Vec<(String, i32)>;

    /// `kSecureDnsModes`: `(mode, name)` pairs from `secure_dns_mode.h`, as the
    /// mode value and the name.
    fn secure_dns_modes(&self) -> Vec<(&'static str, i32)>;
}

/// The parts of `URLRequest` that the functions here read.
pub trait UrlRequestForNetLog {
    /// `creation_time()`.
    fn creation_time(&self) -> TimeTicks;

    /// `net_log()`.
    fn net_log(&self) -> NetLogWithSource<'_>;

    /// `GetStateAsValue(capture_mode)`.
    fn get_state_as_value(&self, capture_mode: NetLogCaptureMode) -> Dict;
}

/// The parts of `URLRequestContext` that the functions here read. The caller
/// implements them on its context type. Methods that take `&mut self` change
/// state in the C++ too, such as the caches of the proxy service.
pub trait UrlRequestContext: FieldTrialGroups {
    /// The request type of the context.
    type Request: UrlRequestForNetLog;

    /// `net_log()`.
    fn net_log(&self) -> Option<&NetLog>;

    /// `url_requests()`: all requests that are alive in the context.
    fn url_requests(&self) -> Vec<&Self::Request>;

    /// `proxy_resolution_service()->GetProxyNetLogValues()`.
    fn proxy_net_log_values(&mut self) -> Dict;

    /// The host resolver info, or `None` if the host resolver has no cache.
    fn host_resolver_info(&mut self) -> Option<HostResolverInfo>;

    /// The names of the DoH providers whose feature is disabled, in the order
    /// of `DohProviderEntry::GetList()`.
    fn disabled_doh_provider_names(&self) -> Vec<String>;

    /// `http_network_session->SocketPoolInfoToValue()`.
    fn socket_pool_info_to_value(&mut self) -> Value;

    /// `http_network_session->http_stream_pool()->GetInfoAsValue()`, or `None`
    /// if there is no stream pool.
    fn http_stream_pool_info_as_value(&mut self) -> Option<Value>;

    /// `http_network_session->SpdySessionPoolInfoToValue()`.
    fn spdy_session_pool_info_to_value(&mut self) -> Value;

    /// `http_network_session->params().enable_http2`.
    fn enable_http2(&mut self) -> bool;

    /// `http_network_session->GetAlpnProtos()`.
    fn alpn_protos(&mut self) -> Vec<NextProto>;

    /// `http_network_session->GetApplicationSettings()`, as `(protocol, settings)`.
    fn application_settings(&mut self) -> Vec<(NextProto, Vec<u8>)>;

    /// `http_server_properties.GetAlternativeServiceInfoAsValue()`.
    fn alternative_service_info_as_value(&mut self) -> Value;

    /// `http_network_session->QuicInfoToValue()`.
    fn quic_info_to_value(&mut self) -> Value;

    /// `http_transaction_factory()->GetCache()`: the HTTP cache, or `None` if
    /// there is no transaction factory or no cache.
    fn http_cache(&self) -> Option<&HttpCache>;

    /// `reporting_service->StatusAsValue()`, or `None` if there is no reporting
    /// service.
    fn reporting_status_as_value(&mut self) -> Option<Value>;

    /// `network_error_logging_service->StatusAsValue()`, or `None` if there is
    /// no network error logging service.
    fn network_error_logging_status_as_value(&mut self) -> Option<Value>;
}

/// `GetDiskCacheBackend`: the disk cache backend of the HTTP cache of `context`,
/// if there is one. It can be an in memory "disk cache".
fn get_disk_cache_backend<C: UrlRequestContext + ?Sized>(context: &C) -> Option<BackendHandle> {
    context.http_cache()?.get_current_backend()
}

/// Reads a statistic as a string. The C++ statistics are `std::string`s, which
/// may hold any bytes, so bytes that are not UTF-8 are replaced.
fn bytes_to_string(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The host resolver part of the net info, read from `HostResolver` and its
/// `HostCache`.
#[derive(Clone, Debug, PartialEq)]
pub struct HostResolverInfo {
    /// `host_resolver->GetDnsConfigAsValue()`.
    pub dns_config: Dict,
    /// The cache, or `None` if the host resolver has no cache.
    pub cache: Option<HostCacheInfo>,
}

/// The cache part of [`HostResolverInfo`].
#[derive(Clone, Debug, PartialEq)]
pub struct HostCacheInfo {
    /// `cache->max_entries()`.
    pub max_entries: usize,
    /// `cache->network_changes()`.
    pub network_changes: i32,
    /// The entries, from `cache->GetList(list, true, kDebug)`.
    pub entries: List,
}

/// `net::Flow`: the trace flow of a NetLogWithSource. It stands in for
/// `perfetto::Flow::ProcessScoped`, since no crate ports Perfetto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// The process scoped flow id.
    pub id: u64,
}

impl Flow {
    /// `perfetto::Flow::ProcessScoped(id)`.
    pub fn process_scoped(id: u64) -> Self {
        Self { id }
    }
}

/// `GetActiveFieldTrialList()`: `"trial:group"` for each active field trial
/// group.
fn get_active_field_trial_list<T: FieldTrialGroups + ?Sized>(source: &T) -> List {
    source
        .active_field_trial_groups()
        .into_iter()
        .map(|(trial_name, group_name)| Value::String(format!("{trial_name}:{group_name}")))
        .collect()
}

/// `RequestCreatedBefore`: returns true if `request1` was created before
/// `request2`.
fn request_created_before<R: UrlRequestForNetLog>(request1: &R, request2: &R) -> bool {
    let net_log1 = request1.net_log();
    let net_log2 = request2.net_log();
    // Only supported when both requests have the same non-null NetLog.
    debug_assert!(match (net_log1.net_log(), net_log2.net_log()) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => false,
    });

    if request1.creation_time() < request2.creation_time() {
        return true;
    }
    if request1.creation_time() > request2.creation_time() {
        return false;
    }
    // If requests were created at the same time, sort by NetLogSource ID. Some
    // NetLog tests assume the returned order exactly matches creation order,
    // even creation times of two events are potentially the same.
    net_log1.source().id < net_log2.source().id
}

/// `GetNetConstants`: a legend for the constants of `net/`.
pub fn get_net_constants<T: NetConstantsTables + ?Sized>(
    tables: &T,
    request_mode: NetConstantsRequestMode,
) -> Dict {
    let mut constants_dict = Dict::new();

    // Version of the file format.
    constants_dict.insert("logFormatVersion".into(), Value::Int(LOG_FORMAT_VERSION));

    // Add a dictionary with information on the relationship between event type
    // enums and their symbolic names.
    constants_dict.insert("logEventTypes".into(), NetLog::get_event_types_as_value());

    // The CertStatus flags and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, constant) in tables.cert_status_flags() {
            dict.insert(name.into(), Value::Int(constant));
        }
        constants_dict.insert("certStatusFlag".into(), Value::Dict(dict));
    }

    // CertVerifier::VerifyFlags and their symbolic names.
    // LINT.IfChange(CertVerifier.VerifyFlags)
    {
        const _: () = assert!(VERIFY_FLAGS_LAST == (1 << 1), "Update with new flags");
        let mut dict = Dict::new();
        dict.insert(
            "VERIFY_DISABLE_NETWORK_FETCHES".into(),
            Value::Int(VERIFY_DISABLE_NETWORK_FETCHES),
        );
        dict.insert(
            "VERIFY_SXG_CT_REQUIREMENTS".into(),
            Value::Int(VERIFY_SXG_CT_REQUIREMENTS),
        );
        constants_dict.insert("certVerifierFlags".into(), Value::Dict(dict));
    }
    // LINT.ThenChange(/net/cert/cert_verifier.h:CertVerifier.VerifyFlags)

    // CertVerifyProc::VerifyFlags and their symbolic names.
    // LINT.IfChange(CertVerifyProc.VerifyFlags)
    {
        assert_eq!(
            tables.cert_verify_proc_flags_last(),
            1 << 3,
            "Update with new flags"
        );
        let [rev_checking_enabled, rev_checking_required_local_anchors, disable_network_fetches, sxg_ct] =
            tables.cert_verify_proc_flags();
        let mut dict = Dict::new();
        dict.insert(
            "VERIFY_REV_CHECKING_ENABLED".into(),
            Value::Int(rev_checking_enabled),
        );
        dict.insert(
            "VERIFY_REV_CHECKING_REQUIRED_LOCAL_ANCHORS".into(),
            Value::Int(rev_checking_required_local_anchors),
        );
        dict.insert(
            "VERIFY_DISABLE_NETWORK_FETCHES".into(),
            Value::Int(disable_network_fetches),
        );
        dict.insert("VERIFY_SXG_CT_REQUIREMENTS".into(), Value::Int(sxg_ct));
        constants_dict.insert("certVerifyFlags".into(), Value::Dict(dict));
    }
    // LINT.ThenChange(/net/cert/cert_verify_proc.h:CertVerifyProc.VerifyFlags)

    // The load flag enums and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, constant) in LOAD_FLAG_LIST {
            dict.insert((*name).into(), Value::Int(*constant));
        }
        constants_dict.insert("loadFlag".into(), Value::Dict(dict));
    }

    // The load state enums and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, constant) in tables.load_state_table() {
            dict.insert(name.into(), Value::Int(constant));
        }
        constants_dict.insert("loadState".into(), Value::Dict(dict));
    }

    // The net error codes and their symbolic names. Zero represents OK.
    {
        let mut dict = Dict::new();
        dict.insert("net::OK".into(), Value::Int(0));
        for (_, error) in NET_ERRORS {
            dict.insert(error_to_short_string(*error), Value::Int(*error));
        }
        constants_dict.insert("netError".into(), Value::Dict(dict));
    }

    // The QUIC error codes and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, error) in tables.quic_error_codes() {
            dict.insert(name, Value::Int(error));
        }
        constants_dict.insert("quicError".into(), Value::Dict(dict));
    }

    // The QUIC RST_STREAM error codes and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, error) in tables.quic_rst_stream_error_codes() {
            dict.insert(name, Value::Int(error));
        }
        constants_dict.insert("quicRstStreamError".into(), Value::Dict(dict));
    }

    // The event phase enums and their symbolic names.
    {
        let mut dict = Dict::new();
        dict.insert(
            "PHASE_BEGIN".into(),
            Value::Int(NetLogEventPhase::Begin as i32),
        );
        dict.insert("PHASE_END".into(), Value::Int(NetLogEventPhase::End as i32));
        dict.insert(
            "PHASE_NONE".into(),
            Value::Int(NetLogEventPhase::None as i32),
        );
        constants_dict.insert("logEventPhase".into(), Value::Dict(dict));
    }

    // The source type enums and their symbolic names.
    constants_dict.insert("logSourceType".into(), NetLog::get_source_types_as_value());

    // The address family enums and their symbolic names.
    {
        let mut dict = Dict::new();
        dict.insert(
            "ADDRESS_FAMILY_UNSPECIFIED".into(),
            Value::Int(AddressFamily::Unspecified as i32),
        );
        dict.insert(
            "ADDRESS_FAMILY_IPV4".into(),
            Value::Int(AddressFamily::Ipv4 as i32),
        );
        dict.insert(
            "ADDRESS_FAMILY_IPV6".into(),
            Value::Int(AddressFamily::Ipv6 as i32),
        );
        constants_dict.insert("addressFamily".into(), Value::Dict(dict));
    }

    // The DnsQueryType enums and their symbolic names.
    {
        let mut dict = Dict::new();
        for (query_type, name) in DNS_QUERY_TYPES {
            dict.insert(name.into(), Value::Int(i32::from(query_type.value())));
        }
        constants_dict.insert("dnsQueryType".into(), Value::Dict(dict));
    }

    // The SecureDnsMode enums and their symbolic names.
    {
        let mut dict = Dict::new();
        for (name, mode) in tables.secure_dns_modes() {
            dict.insert(name.into(), Value::Int(mode));
        }
        constants_dict.insert("secureDnsMode".into(), Value::Dict(dict));
    }

    // How the time ticks values relate to actual system times. Time ticks are
    // used throughout since they are stable across system clock changes.
    // Note: |timeTickOffset| is only comparable to TimeTicks values in
    // milliseconds.
    constants_dict.insert(
        "timeTickOffset".into(),
        net_log_number_value(tick_to_unix_time_offset_ms(tables.clock())),
    );

    // The "clientInfo" key is required for some log readers. Provide a default
    // empty value for compatibility.
    constants_dict.insert("clientInfo".into(), Value::Dict(Dict::new()));

    if request_mode == NetConstantsRequestMode::Tracing {
        return constants_dict;
    }

    // A list of field experiments active at the start of the capture.
    // Additional trials may be enabled later in the browser session.
    constants_dict.insert(
        NET_INFO_FIELD_TRIALS.into(),
        Value::List(get_active_field_trial_list(tables)),
    );

    constants_dict
}

/// `GetNetInfo`: information about the current state of `context`.
///
/// May only be called on `context`'s thread.
pub fn get_net_info<C: UrlRequestContext>(context: &mut C) -> Dict {
    let mut net_info_dict = context.proxy_net_log_values();

    // Log Host Resolver info.
    {
        // As in C++, the host resolver entry is only set if the host resolver
        // has a cache.
        if let Some(HostResolverInfo {
            dns_config,
            cache: Some(cache),
        }) = context.host_resolver_info()
        {
            let mut cache_dict = Dict::new();
            cache_dict.insert(
                "capacity".into(),
                Value::Int(i32::try_from(cache.max_entries).unwrap_or(i32::MAX)),
            );
            cache_dict.insert("network_changes".into(), Value::Int(cache.network_changes));
            cache_dict.insert("entries".into(), Value::List(cache.entries));

            let mut resolver_dict = Dict::new();
            resolver_dict.insert("dns_config".into(), Value::Dict(dns_config));
            resolver_dict.insert("cache".into(), Value::Dict(cache_dict));
            net_info_dict.insert(NET_INFO_HOST_RESOLVER.into(), Value::Dict(resolver_dict));
        }

        // The names of the disabled DoH providers.
        let disabled: List = context
            .disabled_doh_provider_names()
            .into_iter()
            .map(Value::String)
            .collect();
        net_info_dict.insert(
            NET_INFO_DOH_PROVIDERS_DISABLED_DUE_TO_FEATURE.into(),
            Value::List(disabled),
        );
    }

    // Log Socket Pool info.
    net_info_dict.insert(
        NET_INFO_SOCKET_POOL.into(),
        context.socket_pool_info_to_value(),
    );

    // Log HttpStreamPool info.
    if let Some(info) = context.http_stream_pool_info_as_value() {
        net_info_dict.insert(NET_INFO_HTTP_STREAM_POOL.into(), info);
    }

    // Log SPDY Sessions.
    net_info_dict.insert(
        NET_INFO_SPDY_SESSIONS.into(),
        context.spdy_session_pool_info_to_value(),
    );

    // Log SPDY status.
    {
        let mut status_dict = Dict::new();

        status_dict.insert("enable_http2".into(), Value::Bool(context.enable_http2()));

        let alpn_protos = context.alpn_protos();
        if !alpn_protos.is_empty() {
            let mut next_protos_string = String::new();
            for proto in alpn_protos {
                if !next_protos_string.is_empty() {
                    next_protos_string.push(',');
                }
                next_protos_string.push_str(next_proto_to_string(proto));
            }
            status_dict.insert("alpn_protos".into(), Value::String(next_protos_string));
        }

        let application_settings = context.application_settings();
        if !application_settings.is_empty() {
            let mut application_settings_dict = Dict::new();
            for (proto, settings) in application_settings {
                application_settings_dict.insert(
                    next_proto_to_string(proto).into(),
                    Value::String(chromium_base::strings::hex_encode(&settings)),
                );
            }
            status_dict.insert(
                "application_settings".into(),
                Value::Dict(application_settings_dict),
            );
        }

        net_info_dict.insert(NET_INFO_SPDY_STATUS.into(), Value::Dict(status_dict));
    }

    // Log ALT_SVC mappings.
    net_info_dict.insert(
        NET_INFO_ALT_SVC_MAPPINGS.into(),
        context.alternative_service_info_as_value(),
    );

    // Log QUIC info.
    net_info_dict.insert(NET_INFO_QUIC.into(), context.quic_info_to_value());

    // Log HTTP Cache info.
    {
        let mut info_dict = Dict::new();
        let mut stats_dict = Dict::new();

        // Extract the statistics key/value pairs from the backend.
        if let Some(backend) = get_disk_cache_backend(context) {
            let mut stats = Vec::new();
            backend.borrow_mut().get_stats(&mut stats);
            for (key, value) in stats {
                stats_dict.insert(bytes_to_string(key), Value::String(bytes_to_string(value)));
            }
        }
        info_dict.insert("stats".into(), Value::Dict(stats_dict));

        net_info_dict.insert(NET_INFO_HTTP_CACHE.into(), Value::Dict(info_dict));
    }

    // Log Reporting API info. Reporting is treated as enabled.
    {
        if let Some(mut reporting_value) = context.reporting_status_as_value() {
            if let Some(nel) = context.network_error_logging_status_as_value() {
                if let Value::Dict(dict) = &mut reporting_value {
                    dict.insert("networkErrorLogging".into(), nel);
                }
            }
            net_info_dict.insert(NET_INFO_REPORTING.into(), reporting_value);
        } else {
            let mut dict = Dict::new();
            dict.insert("reportingEnabled".into(), Value::Bool(false));
            net_info_dict.insert(NET_INFO_REPORTING.into(), Value::Dict(dict));
        }
    }

    // Log currently-active field trials. New trials may have been enabled since
    // the start of this browser session (crbug.com/1133396).
    net_info_dict.insert(
        NET_INFO_FIELD_TRIALS.into(),
        Value::List(get_active_field_trial_list(context)),
    );

    net_info_dict
}

/// `CreateNetLogEntriesForActiveObjects`: passes the entries of the requests
/// that are alive in `contexts` to `observer`, oldest request first.
///
/// All contexts must use the same NetLog. The requests are sorted by creation
/// time, so an entry is made for each request in that order.
pub fn create_net_log_entries_for_active_objects<C: UrlRequestContext>(
    contexts: &[&C],
    observer: &mut dyn ThreadSafeObserver,
) {
    // Put together the list of all requests.
    let mut requests: Vec<&C::Request> = Vec::new();
    for &context in contexts {
        // Contexts should all be using the same NetLog.
        debug_assert!(
            match (
                contexts.first().and_then(|c| c.net_log()),
                context.net_log()
            ) {
                (Some(a), Some(b)) => std::ptr::eq(a, b),
                (None, None) => true,
                _ => false,
            },
            "Contexts should all be using the same NetLog"
        );
        requests.extend(context.url_requests());
    }

    // Sort by creation time.
    requests.sort_by(|a, b| {
        if request_created_before(*a, *b) {
            Ordering::Less
        } else if request_created_before(*b, *a) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });

    // Create fake events. The default capture mode is used for simplicity:
    // the capture mode of `observer` cannot be read before it is added to the
    // NetLog, and it only affects inlined credentials in the URL.
    for request in requests {
        let entry = NetLogEntry::new(
            NetLogEventType::RequestAlive,
            *request.net_log().source(),
            NetLogEventPhase::Begin,
            request.creation_time(),
            request.get_state_as_value(NetLogCaptureMode::Default),
        );
        observer.on_add_entry(&entry);
    }
}

/// `NetLogWithSourceToFlow`: the trace flow of `net_log`.
pub fn net_log_with_source_to_flow(net_log: &NetLogWithSource<'_>) -> Flow {
    let net_log_addr = net_log
        .net_log()
        .map_or(0u64, |n| n as *const NetLog as usize as u64);
    let flow_id = (net_log_addr << 32) | u64::from(net_log.source().id);
    Flow::process_scoped(flow_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_log_s1::net_log_source::NetLogSource;
    use net_log_s1::net_log_source_type::NetLogSourceType;

    /// A request that only holds what the functions here read.
    struct FakeRequest {
        net_log: NetLogWithSource<'static>,
        creation_time: TimeTicks,
    }

    impl UrlRequestForNetLog for FakeRequest {
        fn creation_time(&self) -> TimeTicks {
            self.creation_time
        }

        fn net_log(&self) -> NetLogWithSource<'_> {
            self.net_log
        }

        fn get_state_as_value(&self, _capture_mode: NetLogCaptureMode) -> Dict {
            let mut dict = Dict::new();
            dict.insert("url".into(), Value::String("https://c.test/d".into()));
            dict
        }
    }

    /// A context with a list of requests and fixed tables.
    struct FakeContext {
        net_log: &'static NetLog,
        requests: Vec<FakeRequest>,
        clock: TestClock,
        host_resolver: Option<HostResolverInfo>,
    }

    impl FieldTrialGroups for FakeContext {
        fn active_field_trial_groups(&self) -> Vec<(String, String)> {
            vec![("NewFieldTrial".into(), "Active".into())]
        }
    }

    impl NetConstantsTables for FakeContext {
        fn clock(&self) -> &dyn Clock {
            &self.clock
        }

        fn load_state_table(&self) -> Vec<(&'static str, i32)> {
            vec![("IDLE", 0)]
        }

        fn cert_status_flags(&self) -> Vec<(&'static str, i32)> {
            vec![("CERT_STATUS_COMMON_NAME_INVALID", 1)]
        }

        fn cert_verify_proc_flags(&self) -> [i32; 4] {
            [0; 4]
        }

        fn cert_verify_proc_flags_last(&self) -> i32 {
            1 << 3
        }

        fn quic_error_codes(&self) -> Vec<(String, i32)> {
            vec![]
        }

        fn quic_rst_stream_error_codes(&self) -> Vec<(String, i32)> {
            vec![]
        }

        fn secure_dns_modes(&self) -> Vec<(&'static str, i32)> {
            vec![]
        }
    }

    impl UrlRequestContext for FakeContext {
        type Request = FakeRequest;

        fn net_log(&self) -> Option<&NetLog> {
            Some(self.net_log)
        }

        fn url_requests(&self) -> Vec<&FakeRequest> {
            self.requests.iter().collect()
        }

        fn proxy_net_log_values(&mut self) -> Dict {
            Dict::new()
        }

        fn host_resolver_info(&mut self) -> Option<HostResolverInfo> {
            self.host_resolver.clone()
        }

        fn disabled_doh_provider_names(&self) -> Vec<String> {
            vec!["Google".into()]
        }

        fn socket_pool_info_to_value(&mut self) -> Value {
            Value::Dict(Dict::new())
        }

        fn http_stream_pool_info_as_value(&mut self) -> Option<Value> {
            None
        }

        fn spdy_session_pool_info_to_value(&mut self) -> Value {
            Value::Dict(Dict::new())
        }

        fn enable_http2(&mut self) -> bool {
            true
        }

        fn alpn_protos(&mut self) -> Vec<NextProto> {
            vec![]
        }

        fn application_settings(&mut self) -> Vec<(NextProto, Vec<u8>)> {
            vec![]
        }

        fn alternative_service_info_as_value(&mut self) -> Value {
            Value::List(vec![])
        }

        fn quic_info_to_value(&mut self) -> Value {
            Value::Dict(Dict::new())
        }

        fn http_cache(&self) -> Option<&HttpCache> {
            None
        }

        fn reporting_status_as_value(&mut self) -> Option<Value> {
            None
        }

        fn network_error_logging_status_as_value(&mut self) -> Option<Value> {
            None
        }
    }

    /// Records the entries that it is given.
    #[derive(Default)]
    struct RecordingObserver {
        entries: Vec<NetLogEntry>,
    }

    impl ThreadSafeObserver for RecordingObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.entries.push(entry.clone());
        }
    }

    fn leaked_net_log() -> &'static NetLog {
        Box::leak(Box::new(NetLog::new()))
    }

    fn request(net_log: &'static NetLog, creation_time: TimeTicks) -> FakeRequest {
        FakeRequest {
            net_log: NetLogWithSource::make(Some(net_log), NetLogSourceType::UrlRequest),
            creation_time,
        }
    }

    fn fake_context(net_log: &'static NetLog) -> FakeContext {
        FakeContext {
            net_log,
            requests: vec![],
            clock: TestClock::default(),
            host_resolver: None,
        }
    }

    #[test]
    fn host_resolver_entry_needs_a_cache() {
        let net_log = leaked_net_log();

        // Without a host resolver, there is no host resolver entry.
        let mut context = fake_context(net_log);
        let net_info = get_net_info(&mut context);
        assert!(!net_info.contains_key(NET_INFO_HOST_RESOLVER));

        // A host resolver without a cache has no entry either, as in C++.
        context.host_resolver = Some(HostResolverInfo {
            dns_config: Dict::new(),
            cache: None,
        });
        let net_info = get_net_info(&mut context);
        assert!(!net_info.contains_key(NET_INFO_HOST_RESOLVER));
        // The disabled DoH providers are still listed.
        assert!(net_info.contains_key(NET_INFO_DOH_PROVIDERS_DISABLED_DUE_TO_FEATURE));

        // With a cache, the entry has the DNS config and the cache.
        context.host_resolver = Some(HostResolverInfo {
            dns_config: Dict::new(),
            cache: Some(HostCacheInfo {
                max_entries: 100,
                network_changes: 2,
                entries: vec![],
            }),
        });
        let net_info = get_net_info(&mut context);
        let Some(Value::Dict(resolver)) = net_info.get(NET_INFO_HOST_RESOLVER) else {
            panic!("hostResolver is missing");
        };
        assert!(resolver.contains_key("dns_config"));
        let Some(Value::Dict(cache)) = resolver.get("cache") else {
            panic!("cache is missing");
        };
        assert_eq!(cache.get("capacity"), Some(&Value::Int(100)));
        assert_eq!(cache.get("network_changes"), Some(&Value::Int(2)));
    }

    #[test]
    fn net_ok_is_zero_in_net_error() {
        let net_log = leaked_net_log();
        let context = fake_context(net_log);
        let constants = get_net_constants(&context, NetConstantsRequestMode::Default);
        let Some(Value::Dict(net_error)) = constants.get("netError") else {
            panic!("netError is missing");
        };
        assert_eq!(net_error.get("net::OK"), Some(&Value::Int(0)));
    }

    #[test]
    fn tracing_mode_has_no_field_trials() {
        let net_log = leaked_net_log();
        let context = fake_context(net_log);
        let constants = get_net_constants(&context, NetConstantsRequestMode::Tracing);
        assert!(!constants.contains_key(NET_INFO_FIELD_TRIALS));
        let full = get_net_constants(&context, NetConstantsRequestMode::Default);
        assert!(full.contains_key(NET_INFO_FIELD_TRIALS));
    }

    #[test]
    fn net_info_includes_field_trials_and_disabled_doh_providers() {
        let net_log = leaked_net_log();
        let mut context = fake_context(net_log);
        let net_info = get_net_info(&mut context);
        assert_eq!(
            net_info.get(NET_INFO_FIELD_TRIALS),
            Some(&Value::List(vec![Value::String(
                "NewFieldTrial:Active".into()
            )]))
        );
        assert_eq!(
            net_info.get(NET_INFO_DOH_PROVIDERS_DISABLED_DUE_TO_FEATURE),
            Some(&Value::List(vec![Value::String("Google".into())]))
        );
    }

    #[test]
    fn net_info_http_cache_has_stats_dict_without_backend() {
        let net_log = leaked_net_log();
        let mut context = fake_context(net_log);
        let net_info = get_net_info(&mut context);
        let Some(Value::Dict(cache)) = net_info.get(NET_INFO_HTTP_CACHE) else {
            panic!("httpCacheInfo is missing");
        };
        assert_eq!(cache.get("stats"), Some(&Value::Dict(Dict::new())));
    }

    #[test]
    fn active_entries_are_sorted_by_creation_time_then_source_id() {
        let net_log = leaked_net_log();
        let mut context = fake_context(net_log);
        let late = TimeTicks::from_origin(TimeDelta::from_millis(30));
        let early = TimeTicks::from_origin(TimeDelta::from_millis(10));
        // Created in this order: late, early, early.
        context.requests.push(request(net_log, late));
        context.requests.push(request(net_log, early));
        context.requests.push(request(net_log, early));
        let ids: Vec<u32> = context
            .requests
            .iter()
            .map(|r| r.net_log.source().id)
            .collect();

        let mut observer = RecordingObserver::default();
        create_net_log_entries_for_active_objects(&[&context], &mut observer);

        assert_eq!(observer.entries.len(), 3);
        let entry_ids: Vec<u32> = observer.entries.iter().map(|e| e.source.id).collect();
        // The early requests come first, ordered by source id, then the late one.
        assert_eq!(entry_ids, vec![ids[1], ids[2], ids[0]]);
        assert!(observer.entries.iter().all(
            |e| e.r#type == NetLogEventType::RequestAlive && e.phase == NetLogEventPhase::Begin
        ));
        assert_eq!(observer.entries[2].time, late);
    }

    #[test]
    fn active_entries_span_multiple_contexts() {
        let net_log = leaked_net_log();
        let mut first = fake_context(net_log);
        let mut second = fake_context(net_log);
        let t1 = TimeTicks::from_origin(TimeDelta::from_millis(5));
        let t2 = TimeTicks::from_origin(TimeDelta::from_millis(1));
        first.requests.push(request(net_log, t1));
        second.requests.push(request(net_log, t2));
        let ids = [
            first.requests[0].net_log.source().id,
            second.requests[0].net_log.source().id,
        ];

        let mut observer = RecordingObserver::default();
        create_net_log_entries_for_active_objects(&[&first, &second], &mut observer);

        let entry_ids: Vec<u32> = observer.entries.iter().map(|e| e.source.id).collect();
        assert_eq!(entry_ids, vec![ids[1], ids[0]]);
    }

    #[test]
    fn no_requests_gives_no_entries() {
        let net_log = leaked_net_log();
        let context = fake_context(net_log);
        let mut observer = RecordingObserver::default();
        create_net_log_entries_for_active_objects(&[&context], &mut observer);
        assert!(observer.entries.is_empty());
    }

    #[test]
    fn flow_id_combines_log_address_and_source_id() {
        let net_log = leaked_net_log();
        let log_with_source = NetLogWithSource::make(Some(net_log), NetLogSourceType::UrlRequest);
        let flow = net_log_with_source_to_flow(&log_with_source);
        let expected = ((net_log as *const NetLog as usize as u64) << 32)
            | u64::from(log_with_source.source().id);
        assert_eq!(flow, Flow::process_scoped(expected));
        assert_eq!(flow.id, expected);
    }

    #[test]
    fn flow_without_net_log_uses_only_the_source_id() {
        // Without a NetLog the address part is zero, as for a null pointer.
        let log_with_source = NetLogWithSource::make_from_source(
            None,
            &NetLogSource::new(NetLogSourceType::UrlRequest, 7),
        );
        let expected = u64::from(log_with_source.source().id);
        assert_eq!(net_log_with_source_to_flow(&log_with_source).id, expected);
    }
}
