// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/origin_trials/origin_trials_utils.{h,cc}`.

use net_http_s1::http_response_headers::HttpResponseHeaders;

/// `GetHeaderValues`: every value of the header `header_name`, in order. A
/// missing set of headers gives no values.
fn get_header_values(header_name: &[u8], headers: Option<&HttpResponseHeaders>) -> Vec<Vec<u8>> {
    let Some(headers) = headers else {
        return Vec::new();
    };
    let mut iter: usize = 0;
    let mut values = Vec::new();
    while let Some(value) = headers.enumerate_header(Some(&mut iter), header_name) {
        values.push(value.to_vec());
    }
    values
}

/// `GetOriginTrialHeaderValues`: the values of the "Origin-Trial" header.
pub fn get_origin_trial_header_values(headers: Option<&HttpResponseHeaders>) -> Vec<Vec<u8>> {
    get_header_values(b"Origin-Trial", headers)
}

/// `GetCriticalOriginTrialHeaderValues`: the values of the
/// "Critical-Origin-Trial" header.
pub fn get_critical_origin_trial_header_values(
    headers: Option<&HttpResponseHeaders>,
) -> Vec<Vec<u8>> {
    get_header_values(b"Critical-Origin-Trial", headers)
}
