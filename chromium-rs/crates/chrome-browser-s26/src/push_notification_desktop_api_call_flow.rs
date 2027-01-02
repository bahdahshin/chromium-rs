// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/push_notification/server_client/push_notification_desktop_api_call_flow.{h,cc}`.
//!
//! The class is an interface whose methods are pure virtual, so it is a trait.
//! `GetErrorForHttpResponseCode` is a provided method. The `operator<<` is the
//! `Display` implementation of the error enum.

use std::fmt;
use std::rc::Rc;

use net_log_s1::network_traffic_annotation::PartialNetworkTrafficAnnotationTag;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_s2::gurl::GURL;

/// `PushNotificationDesktopApiCallFlow::PushNotificationApiCallFlowError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PushNotificationApiCallFlowError {
    /// Request could not be completed because the device is offline or has
    /// issues sending the HTTP request.
    Offline,
    /// Server endpoint could not be found.
    EndpointNotFound,
    /// Authentication error contacting back-end.
    AuthenticationError,
    /// Request was invalid.
    BadRequest,
    /// The server responded, but the response was not formatted correctly.
    ResponseMalformed,
    /// Internal server error.
    InternalServerError,
    /// Unknown result.
    Unknown,
}

impl fmt::Display for PushNotificationApiCallFlowError {
    /// `operator<<` of the error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            PushNotificationApiCallFlowError::Offline => "[offline]",
            PushNotificationApiCallFlowError::EndpointNotFound => "[endpoint not found]",
            PushNotificationApiCallFlowError::AuthenticationError => "[authentication error]",
            PushNotificationApiCallFlowError::BadRequest => "[bad request]",
            PushNotificationApiCallFlowError::ResponseMalformed => "[response malformed]",
            PushNotificationApiCallFlowError::InternalServerError => "[internal server error]",
            PushNotificationApiCallFlowError::Unknown => "[unknown]",
        };
        f.write_str(text)
    }
}

/// `PushNotificationDesktopApiCallFlow::ResultCallback`: receives the
/// bytes of the serialized response proto.
pub type ResultCallback = Box<dyn FnOnce(&[u8])>;

/// `PushNotificationDesktopApiCallFlow::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(PushNotificationApiCallFlowError)>;

/// `PushNotificationDesktopApiCallFlow::QueryParameters`: key-value pairs. A
/// key can have several values.
pub type QueryParameters = Vec<(String, String)>;

/// `PushNotificationDesktopApiCallFlow`: the API calls of the push notification
/// service.
pub trait PushNotificationDesktopApiCallFlow {
    /// `GetErrorForHttpResponseCode`.
    fn get_error_for_http_response_code(
        &self,
        response_code: i32,
    ) -> PushNotificationApiCallFlowError {
        if response_code == 400 {
            return PushNotificationApiCallFlowError::BadRequest;
        }
        if response_code == 403 {
            return PushNotificationApiCallFlowError::AuthenticationError;
        }
        if response_code == 404 {
            return PushNotificationApiCallFlowError::EndpointNotFound;
        }
        if (500..600).contains(&response_code) {
            return PushNotificationApiCallFlowError::InternalServerError;
        }
        PushNotificationApiCallFlowError::Unknown
    }

    /// Starts the API POST request call.
    ///
    /// `request_url` is the URL endpoint of the API request.
    /// `serialized_request` is a serialized proto with the request data.
    /// `access_token` is the access token to make the request with.
    /// `result_callback` is called with the serialized response proto when the
    /// flow completes successfully. `error_callback` is called when it fails.
    fn start_post_request(
        &mut self,
        request_url: &GURL,
        serialized_request: &str,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    );

    /// Starts the API PATCH request call. The arguments are as for
    /// [`Self::start_post_request`].
    fn start_patch_request(
        &mut self,
        request_url: &GURL,
        serialized_request: &str,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    );

    /// Starts the API GET request call. `request_as_query_parameters` is the
    /// request proto as key-value pairs sent as query parameters. The other
    /// arguments are as for [`Self::start_post_request`].
    fn start_get_request(
        &mut self,
        request_url: &GURL,
        request_as_query_parameters: &QueryParameters,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    );

    /// Sets the partial network traffic annotation of the requests.
    fn set_partial_network_traffic_annotation(
        &mut self,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flow;

    impl PushNotificationDesktopApiCallFlow for Flow {
        fn start_post_request(
            &mut self,
            _request_url: &GURL,
            _serialized_request: &str,
            _url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
            _access_token: &str,
            _result_callback: ResultCallback,
            _error_callback: ErrorCallback,
        ) {
        }

        fn start_patch_request(
            &mut self,
            _request_url: &GURL,
            _serialized_request: &str,
            _url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
            _access_token: &str,
            _result_callback: ResultCallback,
            _error_callback: ErrorCallback,
        ) {
        }

        fn start_get_request(
            &mut self,
            _request_url: &GURL,
            _request_as_query_parameters: &QueryParameters,
            _url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
            _access_token: &str,
            _result_callback: ResultCallback,
            _error_callback: ErrorCallback,
        ) {
        }

        fn set_partial_network_traffic_annotation(
            &mut self,
            _partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
        ) {
        }
    }

    #[test]
    fn http_response_codes_map_to_errors() {
        let flow = Flow;
        assert_eq!(
            flow.get_error_for_http_response_code(400),
            PushNotificationApiCallFlowError::BadRequest
        );
        assert_eq!(
            flow.get_error_for_http_response_code(403),
            PushNotificationApiCallFlowError::AuthenticationError
        );
        assert_eq!(
            flow.get_error_for_http_response_code(404),
            PushNotificationApiCallFlowError::EndpointNotFound
        );
        assert_eq!(
            flow.get_error_for_http_response_code(500),
            PushNotificationApiCallFlowError::InternalServerError
        );
        assert_eq!(
            flow.get_error_for_http_response_code(599),
            PushNotificationApiCallFlowError::InternalServerError
        );
        assert_eq!(
            flow.get_error_for_http_response_code(600),
            PushNotificationApiCallFlowError::Unknown
        );
        assert_eq!(
            flow.get_error_for_http_response_code(200),
            PushNotificationApiCallFlowError::Unknown
        );
    }

    #[test]
    fn error_display_text() {
        assert_eq!(
            PushNotificationApiCallFlowError::Offline.to_string(),
            "[offline]"
        );
        assert_eq!(
            PushNotificationApiCallFlowError::ResponseMalformed.to_string(),
            "[response malformed]"
        );
        assert_eq!(
            PushNotificationApiCallFlowError::Unknown.to_string(),
            "[unknown]"
        );
    }
}
