// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the retry tests of `SimpleURLLoaderTest` in
//! `simple_url_loader_unittest.cc` that use a mock loader.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_NETWORK_CHANGED, ERR_TIMED_OUT, OK};
use url_s2::gurl::GURL;

use super::event_tests::parking_fixture;
use super::matrix_tests::{for_each_case, request_with_method, Fixture};
use super::mock_loader::{Event, MockConfig, MockFactory};
use super::scripted_server::{DownloadType, Helper};
use super::upload_tests::with_loader;
use super::SimpleURLLoader;

/// One `TestCase` of `RetryOnNetworkChange`.
struct NetworkChangeCase {
    max_retries: i32,
    retry_mode: i32,
    /// The network changes before the successful response.
    num_network_changes: usize,
    expect_success: bool,
    expected_num_requests: usize,
}

/// `RetryOnNetworkChange`: the request is retried on a network change, as many
/// times as the retry options allow, and never on other failures.
#[test]
fn retry_on_network_change() {
    // The events up to, and including, a network change. Since the loader waits
    // for the body buffer to close before it retries, every response has a
    // matching body buffer closed event.
    let network_changed_events: Vec<Vec<Event>> = vec![
        vec![Event::ResponseCompleteNetworkChanged],
        vec![
            Event::ReceivedResponseNoData,
            Event::ResponseCompleteNetworkChanged,
        ],
        vec![
            Event::ReceivedResponse,
            Event::BodyBufferClosed,
            Event::ResponseCompleteNetworkChanged,
        ],
        vec![
            Event::ReceivedResponse,
            Event::ResponseCompleteNetworkChanged,
            Event::BodyBufferClosed,
        ],
        vec![
            Event::ReceivedResponse,
            Event::BodyDataRead,
            Event::BodyBufferClosed,
            Event::ResponseCompleteNetworkChanged,
        ],
        vec![
            Event::ReceivedResponse,
            Event::BodyDataRead,
            Event::ResponseCompleteNetworkChanged,
            Event::BodyBufferClosed,
        ],
        vec![
            Event::ReceivedRedirect,
            Event::ResponseCompleteNetworkChanged,
        ],
    ];
    let test_cases = [
        // No retry on network change when retries disabled.
        NetworkChangeCase {
            max_retries: 0,
            retry_mode: SimpleURLLoader::RETRY_NEVER,
            num_network_changes: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        // No retry on network change when retries enabled on 5xx response.
        NetworkChangeCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX,
            num_network_changes: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        // As many retries allowed as network changes.
        NetworkChangeCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_network_changes: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        NetworkChangeCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE | SimpleURLLoader::RETRY_ON_5XX,
            num_network_changes: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        NetworkChangeCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_network_changes: 2,
            expect_success: true,
            expected_num_requests: 3,
        },
        // More retries than network changes.
        NetworkChangeCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_network_changes: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        // Fewer retries than network changes.
        NetworkChangeCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_network_changes: 2,
            expect_success: false,
            expected_num_requests: 2,
        },
    ];
    for_each_case(false, |case| {
        for network_events in &network_changed_events {
            for test_case in &test_cases {
                let (fx, parked) = parking_fixture(case);
                let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
                for _ in 0..test_case.num_network_changes {
                    mock.add_events(network_events);
                }
                if test_case.expect_success {
                    // A valid response with a 1-byte body.
                    mock.add_events(&[
                        Event::ReceivedResponse,
                        Event::BodyDataRead,
                        Event::BodyBufferClosed,
                        Event::ResponseComplete,
                    ]);
                }
                let (helper, factory) = fx.helper_with_factory(
                    mock.clone(),
                    case,
                    request_with_method("foo://bar/initial", b"GET"),
                );
                with_loader(&helper, |loader| {
                    loader.set_retry_options(test_case.max_retries, test_case.retry_mode);
                });
                let start_helper = helper.clone();
                mock.run_test(
                    &fx.queue,
                    &parked,
                    move || Helper::start(&start_helper, factory, None),
                    true,
                );
                let context = format!(
                    "{case:?} {network_events:?} {}",
                    test_case.expected_num_requests
                );
                if test_case.expect_success {
                    assert_eq!(OK, Fixture::net_error(&helper), "{context}");
                    assert_eq!(
                        Some(OK),
                        Fixture::completion_error_code(&helper),
                        "{context}"
                    );
                    assert_eq!(Some(200), Fixture::response_code(&helper), "{context}");
                    if !case.is_headers_only() {
                        assert_eq!(
                            Some(1),
                            helper.borrow().response_body.as_ref().map(Vec::len),
                            "{context}"
                        );
                    }
                } else {
                    assert_eq!(
                        ERR_NETWORK_CHANGED,
                        Fixture::net_error(&helper),
                        "{context}"
                    );
                    assert_eq!(
                        Some(ERR_NETWORK_CHANGED),
                        Fixture::completion_error_code(&helper),
                        "{context}"
                    );
                    assert_eq!(None, helper.borrow().response_body, "{context}");
                }
                assert_eq!(
                    test_case.expected_num_requests,
                    mock.requested_urls().len(),
                    "{context}"
                );
                for url in mock.requested_urls() {
                    assert_eq!("foo://bar/initial", url, "{context}");
                }
                if case.download_type == DownloadType::AsStream {
                    assert_eq!(
                        test_case.expected_num_requests - 1,
                        helper.borrow().stream_retries,
                        "{context}"
                    );
                }
                let num_retries = with_loader(&helper, |loader| loader.get_num_retries());
                assert_eq!(
                    test_case.expected_num_requests as i32 - 1,
                    num_retries,
                    "{context}"
                );
            }
        }

        // There is no retry for each network change event list when an error other
        // than a network change is received.
        for network_events in &network_changed_events {
            let failed_events: Vec<Event> = network_events
                .iter()
                .map(|event| match event {
                    Event::ResponseCompleteNetworkChanged => Event::ResponseCompleteFailed,
                    other => *other,
                })
                .collect();
            let (fx, parked) = parking_fixture(case);
            let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
            mock.add_events(&failed_events);
            let (helper, factory) = fx.helper_with_factory(
                mock.clone(),
                case,
                request_with_method("foo://bar/initial", b"GET"),
            );
            with_loader(&helper, |loader| {
                loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_NETWORK_CHANGE);
            });
            let start_helper = helper.clone();
            mock.run_test(
                &fx.queue,
                &parked,
                move || Helper::start(&start_helper, factory, None),
                true,
            );
            let context = format!("{case:?} {failed_events:?}");
            assert_eq!(ERR_TIMED_OUT, Fixture::net_error(&helper), "{context}");
            assert_eq!(
                Some(ERR_TIMED_OUT),
                Fixture::completion_error_code(&helper),
                "{context}"
            );
            assert_eq!(None, helper.borrow().response_body, "{context}");
            assert_eq!(1, mock.requested_urls().len(), "{context}");
            if case.download_type == DownloadType::AsStream {
                assert_eq!(0, helper.borrow().stream_retries, "{context}");
            }
        }
    });
}

/// `RetryWithUnboundFactory`: the URLLoaderFactory is disconnected before the
/// request is retried. The retry is still made, before the dead factory is
/// found out.
#[test]
fn retry_with_unbound_factory() {
    for_each_case(false, |case| {
        let (fx, parked) = parking_fixture(case);
        let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
        mock.add_events(&[Event::ResponseCompleteNetworkChanged]);
        // The clone of the factory fails asynchronously, so the retry is made
        // on a disconnected factory.
        mock.disconnect_after_first_request();
        let (helper, factory) = fx.helper_with_factory(
            mock.clone(),
            case,
            request_with_method("foo://bar/", b"GET"),
        );
        with_loader(&helper, |loader| {
            loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_NETWORK_CHANGE);
        });
        let start_helper = helper.clone();
        mock.run_test(
            &fx.queue,
            &parked,
            move || Helper::start(&start_helper, factory, None),
            true,
        );
        assert_eq!(ERR_FAILED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        // The retry is still made, before the dead factory is discovered.
        if case.download_type == DownloadType::AsStream {
            assert_eq!(1, helper.borrow().stream_retries, "{case:?}");
        }
    });
}

/// `RetryAfterRedirect`: a redirect followed by a 501 response is retried, and
/// the second request is redirected and then succeeds.
#[test]
fn retry_after_redirect() {
    for_each_case(false, |case| {
        let initial = "foo://bar/initial";
        let (fx, parked) = parking_fixture(case);
        let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
        mock.add_events(&[Event::ReceivedRedirect, Event::Received501Response]);
        mock.add_events(&[
            Event::ReceivedRedirect,
            Event::ReceivedResponse,
            Event::BodyBufferClosed,
            Event::ResponseComplete,
        ]);
        let num_redirects = Rc::new(RefCell::new(0));
        let urls_before_redirect = Rc::new(RefCell::new(Vec::<String>::new()));
        let (helper, factory) =
            fx.helper_with_factory(mock.clone(), case, request_with_method(initial, b"GET"));
        with_loader(&helper, |loader| {
            loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
            let redirects = num_redirects.clone();
            let urls = urls_before_redirect.clone();
            loader.set_on_redirect_callback(Rc::new(
                move |url_before_redirect: &GURL,
                      _head: &URLResponseHead,
                      _to_be_removed: &mut Vec<String>| {
                    *redirects.borrow_mut() += 1;
                    urls.borrow_mut()
                        .push(String::from_utf8_lossy(url_before_redirect.spec()).into_owned());
                },
            ));
        });
        let start_helper = helper.clone();
        mock.run_test(
            &fx.queue,
            &parked,
            move || Helper::start(&start_helper, factory, None),
            true,
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert!(helper.borrow().response_body.is_some(), "{case:?}");
        }
        assert_eq!(2, *num_redirects.borrow(), "{case:?}");
        assert_eq!(2, mock.requested_urls().len(), "{case:?}");
        for url in mock.requested_urls() {
            assert_eq!(initial, url, "{case:?}");
        }
        assert_eq!(
            vec![initial.to_string(), initial.to_string()],
            *urls_before_redirect.borrow(),
            "{case:?}"
        );
        if case.download_type == DownloadType::AsStream {
            assert_eq!(1, helper.borrow().stream_retries, "{case:?}");
        }
    });
}
