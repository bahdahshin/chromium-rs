// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/load_timing_info_mojom_traits.{h,cc}.
//!
//! Every time is a `TimeTicks` or `Time` in both forms, and the mojom reads of
//! them cannot fail, so every `Read` here returns the value directly, as the
//! C++ `Read` functions return true for any input.

use chromium_mojom::services::network::public::mojom::load_timing_info as wire;
use net_base_s2::load_timing_info::{ConnectTiming, LoadTimingInfo};

/// The getters of `StructTraits<LoadTimingInfoConnectTimingDataView, ConnectTiming>`.
pub fn connect_timing_to_mojom(obj: &ConnectTiming) -> wire::LoadTimingInfoConnectTiming {
    wire::LoadTimingInfoConnectTiming {
        domain_lookup_start: obj.domain_lookup_start,
        domain_lookup_end: obj.domain_lookup_end,
        connect_start: obj.connect_start,
        connect_end: obj.connect_end,
        ssl_start: obj.ssl_start,
        ssl_end: obj.ssl_end,
    }
}

/// `StructTraits<LoadTimingInfoConnectTimingDataView, ConnectTiming>::Read`.
pub fn connect_timing_from_mojom(input: wire::LoadTimingInfoConnectTiming) -> ConnectTiming {
    ConnectTiming {
        domain_lookup_start: input.domain_lookup_start,
        domain_lookup_end: input.domain_lookup_end,
        connect_start: input.connect_start,
        connect_end: input.connect_end,
        ssl_start: input.ssl_start,
        ssl_end: input.ssl_end,
    }
}

/// The getters of `StructTraits<LoadTimingInfoDataView, LoadTimingInfo>`.
pub fn load_timing_info_to_mojom(obj: &LoadTimingInfo) -> wire::LoadTimingInfo {
    wire::LoadTimingInfo {
        socket_reused: obj.socket_reused,
        socket_log_id: obj.socket_log_id,
        request_start_time: obj.request_start_time,
        request_start: obj.request_start,
        proxy_resolve_start: obj.proxy_resolve_start,
        proxy_resolve_end: obj.proxy_resolve_end,
        connect_timing: connect_timing_to_mojom(&obj.connect_timing),
        send_start: obj.send_start,
        send_end: obj.send_end,
        receive_headers_start: obj.receive_headers_start,
        receive_headers_end: obj.receive_headers_end,
        receive_non_informational_headers_start: obj.receive_non_informational_headers_start,
        first_early_hints_time: obj.first_early_hints_time,
        push_start: obj.push_start,
        push_end: obj.push_end,
        service_worker_start_time: obj.service_worker_start_time,
        service_worker_ready_time: obj.service_worker_ready_time,
        service_worker_fetch_start: obj.service_worker_fetch_start,
        service_worker_respond_with_settled: obj.service_worker_respond_with_settled,
        service_worker_router_evaluation_start: obj.service_worker_router_evaluation_start,
        service_worker_cache_lookup_start: obj.service_worker_cache_lookup_start,
    }
}

/// `StructTraits<LoadTimingInfoDataView, LoadTimingInfo>::Read`.
pub fn load_timing_info_from_mojom(input: wire::LoadTimingInfo) -> LoadTimingInfo {
    LoadTimingInfo {
        socket_reused: input.socket_reused,
        socket_log_id: input.socket_log_id,
        request_start_time: input.request_start_time,
        request_start: input.request_start,
        proxy_resolve_start: input.proxy_resolve_start,
        proxy_resolve_end: input.proxy_resolve_end,
        connect_timing: connect_timing_from_mojom(input.connect_timing),
        send_start: input.send_start,
        send_end: input.send_end,
        receive_headers_start: input.receive_headers_start,
        receive_headers_end: input.receive_headers_end,
        receive_non_informational_headers_start: input.receive_non_informational_headers_start,
        first_early_hints_time: input.first_early_hints_time,
        push_start: input.push_start,
        push_end: input.push_end,
        service_worker_start_time: input.service_worker_start_time,
        service_worker_ready_time: input.service_worker_ready_time,
        service_worker_fetch_start: input.service_worker_fetch_start,
        service_worker_router_evaluation_start: input.service_worker_router_evaluation_start,
        service_worker_cache_lookup_start: input.service_worker_cache_lookup_start,
        service_worker_respond_with_settled: input.service_worker_respond_with_settled,
    }
}
