// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_client.h` and
//! `tachyon_client.cc`.

use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromium_base::metrics::Histograms;
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK};

/// Callback that runs when the server rejects the OAuth token. It gets the
/// request back, so that the caller can retry it with a new token.
/// `TachyonClient::AuthFailureCallback`.
pub type AuthFailureCallback = Box<dyn FnOnce(Box<RequestDataWrapper<TachyonResponse>>)>;

/// The part of `network::SimpleURLLoader` that the client reads: the net
/// error, and the HTTP status code when there are response headers.
///
/// `SimpleURLLoader::ResponseInfo()->headers->response_code()` is read through
/// this trait, because the parsed `net::HttpResponseHeaders` is not in the
/// mojom type that the loader exposes. The caller implements it.
pub trait UrlLoaderResponse {
    /// `url_loader->NetError()`.
    fn net_error(&self) -> i32;

    /// The response code, when `ResponseInfo()` and its headers are present.
    /// `None` is `std::nullopt`.
    fn http_status_code(&self) -> Option<i32>;
}

/// `TachyonClient`: the interface of the client that sends requests. The
/// statics of the C++ class are free functions in this module.
pub trait TachyonClient {
    /// `TachyonClient::StartRequest`. Sends the request with `oauth_token`.
    fn start_request(
        &self,
        request_data: Box<RequestDataWrapper<TachyonResponse>>,
        oauth_token: String,
        auth_failure_cb: AuthFailureCallback,
    );
}

/// `TachyonClient::HandleResponse`.
///
/// Turns the result of a request into a `TachyonResponse`. An auth error goes
/// to `auth_failure_cb` with the request, and every other result goes to the
/// request's `response_cb`. The loader is dropped at the end, as `unique_ptr`
/// does in C++.
///
/// The C++ `VLOG_IF` is not ported, because logging is not in this crate.
pub fn handle_response<L: UrlLoaderResponse>(
    url_loader: L,
    request_data: Box<RequestDataWrapper<TachyonResponse>>,
    auth_failure_cb: AuthFailureCallback,
    response_body: Option<Vec<u8>>,
) {
    let response = TachyonResponse::from_net_result(
        url_loader.net_error(),
        url_loader.http_status_code(),
        response_body,
    );
    if response.status() == Status::AuthError {
        auth_failure_cb(request_data);
        return;
    }
    let RequestDataWrapper { response_cb, .. } = *request_data;
    response_cb(response);
}

/// `TachyonClient::MaybeRecordUma`.
///
/// Records `Ash.Boca.Babelorca.<uma_name>.HttpResponseCodeOrNetError` in
/// `histograms`. The C++ records through the global `UmaHistogramSparse`, and
/// here the caller passes the recorder instead.
///
/// The net error is recorded when it is not OK and not
/// `ERR_HTTP_RESPONSE_CODE_FAILURE`, and the HTTP status code otherwise.
///
/// # Panics
///
/// Panics when the net error is `ERR_HTTP_RESPONSE_CODE_FAILURE` and there is
/// no HTTP status code. The C++ calls `value()` on an empty `std::optional`
/// there, which is a CHECK failure. The C++ `VLOG` is not ported.
pub fn maybe_record_uma<L: UrlLoaderResponse>(
    url_loader: &L,
    request_data_uma_name: Option<&str>,
    histograms: &Histograms,
) {
    let Some(uma_name) = request_data_uma_name else {
        return;
    };
    let http_status_code = url_loader.http_status_code();
    let net_error = url_loader.net_error();
    if net_error == OK && http_status_code.is_none() {
        return;
    }
    let is_net_error = net_error != OK && net_error != ERR_HTTP_RESPONSE_CODE_FAILURE;
    let value = if is_net_error {
        i64::from(net_error)
    } else {
        // The C++ `value()` CHECKs that the optional has a value.
        let code = http_status_code
            .unwrap_or_else(|| panic!("MaybeRecordUma: no HTTP status code for a response"));
        i64::from(code)
    };
    let name = format!("Ash.Boca.Babelorca.{uma_name}.HttpResponseCodeOrNetError");
    histograms.record(&name, value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::metrics::Histograms;
    use net_http_s1::http_status_code::HttpStatusCode;
    use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

    /// A loader with fixed results.
    struct FakeLoader {
        net_error: i32,
        status: Option<i32>,
    }

    impl UrlLoaderResponse for FakeLoader {
        fn net_error(&self) -> i32 {
            self.net_error
        }
        fn http_status_code(&self) -> Option<i32> {
            self.status
        }
    }

    fn annotation() -> NetworkTrafficAnnotationTag {
        NetworkTrafficAnnotationTag {
            unique_id_hash_code: 1,
        }
    }

    fn wrapper(
        uma_name: Option<&str>,
        response: Rc<RefCell<Option<TachyonResponse>>>,
    ) -> Box<RequestDataWrapper<TachyonResponse>> {
        let mut w = RequestDataWrapper::new(
            annotation(),
            "https://example.com/",
            0,
            Box::new(move |r: TachyonResponse| {
                *response.borrow_mut() = Some(r);
            }),
        );
        w.uma_name = uma_name.map(str::to_owned);
        Box::new(w)
    }

    #[test]
    fn handle_response_success_goes_to_response_cb() {
        let got = Rc::new(RefCell::new(None));
        let auth_called = Rc::new(RefCell::new(false));
        let auth_flag = auth_called.clone();
        let loader = FakeLoader {
            net_error: OK,
            status: Some(HttpStatusCode::HTTP_OK.0),
        };
        handle_response(
            loader,
            wrapper(None, got.clone()),
            Box::new(move |_| *auth_flag.borrow_mut() = true),
            Some(b"{}".to_vec()),
        );
        assert!(!*auth_called.borrow());
        let response = got.borrow_mut().take();
        let response = response.unwrap_or_else(|| panic!("response_cb not run"));
        assert_eq!(response.status(), Status::Ok);
        assert_eq!(response.response_body(), b"{}");
    }

    #[test]
    fn handle_response_auth_error_goes_to_auth_failure_cb() {
        let got = Rc::new(RefCell::new(None));
        let auth_seen = Rc::new(RefCell::new(None));
        let auth_slot = auth_seen.clone();
        let loader = FakeLoader {
            net_error: OK,
            status: Some(HttpStatusCode::HTTP_UNAUTHORIZED.0),
        };
        handle_response(
            loader,
            wrapper(None, got.clone()),
            Box::new(move |request| *auth_slot.borrow_mut() = Some(request.url)),
            None,
        );
        assert!(got.borrow().is_none());
        assert_eq!(auth_seen.borrow().as_deref(), Some("https://example.com/"));
    }

    #[test]
    fn maybe_record_uma_without_name_records_nothing() {
        let histograms = Histograms::default();
        let loader = FakeLoader {
            net_error: OK,
            status: Some(200),
        };
        maybe_record_uma(&loader, None, &histograms);
        assert_eq!(
            histograms.total("Ash.Boca.Babelorca.x.HttpResponseCodeOrNetError"),
            0
        );
    }

    #[test]
    fn maybe_record_uma_records_http_code() {
        let histograms = Histograms::default();
        let loader = FakeLoader {
            net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
            status: Some(404),
        };
        maybe_record_uma(&loader, Some("CreateSpace"), &histograms);
        assert_eq!(
            histograms.samples("Ash.Boca.Babelorca.CreateSpace.HttpResponseCodeOrNetError"),
            vec![404]
        );
    }

    #[test]
    fn maybe_record_uma_records_net_error() {
        let histograms = Histograms::default();
        let loader = FakeLoader {
            net_error: -106,
            status: None,
        };
        maybe_record_uma(&loader, Some("CreateSpace"), &histograms);
        assert_eq!(
            histograms.samples("Ash.Boca.Babelorca.CreateSpace.HttpResponseCodeOrNetError"),
            vec![-106]
        );
    }

    #[test]
    fn maybe_record_uma_ok_without_code_records_nothing() {
        let histograms = Histograms::default();
        let loader = FakeLoader {
            net_error: OK,
            status: None,
        };
        maybe_record_uma(&loader, Some("CreateSpace"), &histograms);
        assert_eq!(
            histograms.total("Ash.Boca.Babelorca.CreateSpace.HttpResponseCodeOrNetError"),
            0
        );
    }
}
