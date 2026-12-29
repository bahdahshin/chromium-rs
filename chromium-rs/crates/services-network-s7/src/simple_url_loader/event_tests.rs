// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the event-sequence tests of `SimpleURLLoaderTest` in
//! `simple_url_loader_unittest.cc`. Each test gives a mock loader a list of
//! messages and pipe actions, in an order that the loader must handle, and
//! checks the result. They run for every case of the C++ `SimpleURLLoaderTest`
//! instantiation.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s2::net_error_list::{ERR_FAILED, ERR_TIMED_OUT, ERR_UNEXPECTED, OK};
use services_network_s6::resource_request::ResourceRequest;

use super::matrix_tests::{for_each_case, request_with_method, Case, Fixture, ReadAndDiscard};
use super::mock_loader::{Event, MockConfig, MockFactory, Parked, ParkingEnvironment};
use super::scripted_server::{Helper, Reply, ScriptedFactory};
use super::upload_tests::{attach_string, long_upload_body};
use super::SimpleUrlLoaderEnvironment;
use chromium_base::task::TaskQueue;

/// A fixture whose loader waits for the mock's events, and the list of the
/// watchers that the mock wakes when it settles.
pub(super) fn parking_fixture(case: Case) -> (Fixture, Parked) {
    let queue = TaskQueue::default();
    let parked = Parked::default();
    let env: Rc<dyn SimpleUrlLoaderEnvironment> = Rc::new(ParkingEnvironment {
        queue: queue.clone(),
        parked: parked.clone(),
    });
    let fx = Fixture::with_env(case, ScriptedFactory::new(|_| Reply::hung()), queue, env);
    (fx, parked)
}

/// The download of `foo://bar/` through a mock loader that sends `events`, run
/// to completion. Returns the fixture that ran it, and the helper.
fn run_mock(case: Case, events: &[Event]) -> (Fixture, Rc<RefCell<Helper>>) {
    let (fx, parked) = parking_fixture(case);
    let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
    mock.add_events(events);
    let request: ResourceRequest = request_with_method("foo://bar/", b"GET");
    let (helper, factory) = fx.helper_with_factory(mock.clone(), case, request);
    let start_helper = helper.clone();
    mock.run_test(
        &fx.queue,
        &parked,
        move || Helper::start(&start_helper, factory, None),
        true,
    );
    (fx, helper)
}

/// Whether the loader has no response head (`ResponseInfo()` is null).
fn response_info_is_none(helper: &Rc<RefCell<Helper>>) -> bool {
    let slot = helper.borrow().loader.clone();
    let guard = slot.borrow();
    guard
        .as_ref()
        .is_some_and(|loader| loader.with_response_info(|info| info.is_none()))
}

/// `Check that the request fails if OnComplete() is called before anything else.`
#[test]
fn response_complete_before_received_response() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(case, &[Event::ResponseComplete]);
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert!(response_info_is_none(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

/// `Check that the request fails if OnComplete() is called before the body pipe
/// is received.`
#[test]
fn response_complete_after_received_response() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[Event::ReceivedResponseNoData, Event::ResponseComplete],
        );
        if case.is_headers_only() {
            assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
            assert!(
                Fixture::completion_error_code(&helper).is_some(),
                "{case:?}"
            );
        } else {
            assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
            assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        }
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn close_client_pipe_before_body_starts() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[Event::ReceivedResponseNoData, Event::ClientPipeClosed],
        );
        assert_eq!(ERR_FAILED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

/// The order in which the client pipe is closed, relative to the body reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClientCloseOrder {
    BeforeData,
    DuringData,
    AfterData,
    AfterBufferClosed,
}

/// This test tries closing the client pipe, or completing the request, in most
/// possible valid orders relative to read events (which always occur in the same
/// order).
#[test]
fn close_client_pipe_order() {
    for_each_case(true, |case| {
        if case.read_and_discard == ReadAndDiscard::Enabled && case.is_headers_only() {
            // There is no client pipe in this case.
            return;
        }
        let close_orders = [
            ClientCloseOrder::BeforeData,
            ClientCloseOrder::DuringData,
            ClientCloseOrder::AfterData,
            ClientCloseOrder::AfterBufferClosed,
        ];
        let close_events = [
            Event::ResponseComplete,
            Event::ResponseCompleteFailed,
            Event::ResponseCompleteTruncated,
            Event::ClientPipeClosed,
        ];
        for close_order in close_orders {
            for close_event in close_events {
                for bytes_received in 0..3u32 {
                    for allow_partial_results in [false, true] {
                        if close_order == ClientCloseOrder::DuringData && bytes_received < 2 {
                            continue;
                        }
                        let mut events = vec![Event::ReceivedResponse];
                        if close_order == ClientCloseOrder::BeforeData {
                            events.push(close_event);
                        }
                        for i in 0..bytes_received {
                            events.push(Event::BodyDataRead);
                            if i == 0 && close_order == ClientCloseOrder::DuringData {
                                events.push(close_event);
                            }
                        }
                        if close_order == ClientCloseOrder::AfterData {
                            events.push(close_event);
                        }
                        events.push(Event::BodyBufferClosed);
                        if close_order == ClientCloseOrder::AfterBufferClosed {
                            events.push(close_event);
                        }
                        let (fx, parked) = parking_fixture(case);
                        let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
                        mock.add_events(&events);
                        let (helper, factory) = fx.helper_with_factory(
                            mock.clone(),
                            case,
                            request_with_method("foo://bar/", b"GET"),
                        );
                        Helper::set_allow_partial_results(&helper, allow_partial_results);
                        let start_helper = helper.clone();
                        mock.run_test(
                            &fx.queue,
                            &parked,
                            move || Helper::start(&start_helper, factory, None),
                            true,
                        );

                        let context = format!(
                            "{case:?} {close_order:?} {close_event:?} {bytes_received} {allow_partial_results}"
                        );
                        assert_eq!(Some(200), Fixture::response_code(&helper), "{context}");
                        let expected_body = vec![b'a'; bytes_received as usize];
                        if close_event == Event::ResponseComplete {
                            assert_eq!(OK, Fixture::net_error(&helper), "{context}");
                            assert_eq!(
                                Some(OK),
                                Fixture::completion_error_code(&helper),
                                "{context}"
                            );
                            if !case.is_headers_only() {
                                assert_eq!(
                                    Some(expected_body),
                                    helper.borrow().response_body,
                                    "{context}"
                                );
                            }
                        } else {
                            if close_event == Event::ResponseCompleteFailed {
                                assert_eq!(ERR_TIMED_OUT, Fixture::net_error(&helper), "{context}");
                                assert_eq!(
                                    Some(ERR_TIMED_OUT),
                                    Fixture::completion_error_code(&helper),
                                    "{context}"
                                );
                            } else {
                                assert_eq!(ERR_FAILED, Fixture::net_error(&helper), "{context}");
                                assert_eq!(
                                    None,
                                    Fixture::completion_error_code(&helper),
                                    "{context}"
                                );
                            }
                            if !allow_partial_results {
                                assert_eq!(None, helper.borrow().response_body, "{context}");
                            } else if !case.is_headers_only() {
                                assert_eq!(
                                    Some(expected_body),
                                    helper.borrow().response_body,
                                    "{context}"
                                );
                            }
                        }
                    }
                }
            }
        }
    });
}

/// Make sure the close client pipe message doesn't cause any issues.
#[test]
fn error_and_close_client_pipe_before_body_starts() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponseNoData,
                Event::ResponseCompleteFailed,
                Event::ClientPipeClosed,
            ],
        );
        assert_eq!(ERR_TIMED_OUT, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(ERR_TIMED_OUT),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

/// Make sure the close client pipe message doesn't cause any issues.
#[test]
fn success_and_close_client_pipe_before_body_complete() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::ResponseComplete,
                Event::ClientPipeClosed,
                Event::BodyDataRead,
                Event::BodyBufferClosed,
            ],
        );
        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(b"a".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
    });
}

/// Make sure the close client pipe message doesn't cause any issues.
#[test]
fn success_and_close_client_pipe_after_body_complete() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::BodyDataRead,
                Event::BodyBufferClosed,
                Event::ResponseComplete,
                Event::ClientPipeClosed,
            ],
        );
        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(b"a".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
    });
}

#[test]
fn double_received_response() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(case, &[Event::ReceivedResponse, Event::ReceivedResponse]);
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn redirect_after_received_response() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(case, &[Event::ReceivedResponse, Event::ReceivedRedirect]);
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn double_body_buffer_received() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(case, &[Event::ReceivedResponse, Event::ReceivedResponse]);
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn unexpected_message_after_body_starts() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::BodyDataRead,
                Event::ReceivedRedirect,
            ],
        );
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn unexpected_message_after_body_starts2() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::BodyDataRead,
                Event::ReceivedResponse,
            ],
        );
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn unexpected_message_after_body_complete() {
    for_each_case(true, |case| {
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::BodyDataRead,
                Event::BodyBufferClosed,
                Event::ReceivedResponse,
            ],
        );
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

#[test]
fn more_data_than_expected() {
    for_each_case(true, |case| {
        if case.read_and_discard == ReadAndDiscard::Enabled && case.is_headers_only() {
            // No data is actually sent in this case.
            return;
        }
        let (_fx, helper) = run_mock(
            case,
            &[
                Event::ReceivedResponse,
                Event::BodyDataRead,
                Event::BodyDataRead,
                Event::BodyBufferClosed,
                Event::ResponseCompleteWithExtraData,
            ],
        );
        assert_eq!(ERR_UNEXPECTED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

/// The upload of a long string through a mock getter that is read twice in a
/// row, with no read of the data in between.
#[test]
fn upload_long_string_start_read_twice() {
    for_each_case(false, |case| {
        let long = long_upload_body();
        let (fx, parked) = parking_fixture(case);
        let mock = MockFactory::new(MockConfig::for_case(case), long.clone());
        mock.add_events(&[
            Event::StartReadLongUploadBody,
            Event::StartReadLongUploadBody,
            Event::WaitForLongUploadBodySize,
            Event::ReadLongUploadBody,
            Event::ReceivedResponse,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]);
        let (helper, factory) = fx.helper_with_factory(
            mock.clone(),
            case,
            request_with_method("foo://bar/", b"POST"),
        );
        attach_string(&helper, long);
        let start_helper = helper.clone();
        mock.run_test(
            &fx.queue,
            &parked,
            move || Helper::start(&start_helper, factory, None),
            true,
        );
        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        if !case.is_headers_only() {
            assert_eq!(Some(Vec::new()), helper.borrow().response_body, "{case:?}");
        }
    });
}

/// The upload of a long string where the read stops after the first byte, and
/// the getter is read again before the data was read.
#[test]
fn upload_long_string_read_part_of_upload_body_before_restart_body_read() {
    for_each_case(false, |case| {
        let long = long_upload_body();
        let (fx, parked) = parking_fixture(case);
        let mock = MockFactory::new(MockConfig::for_case(case), long.clone());
        mock.add_events(&[
            Event::StartReadLongUploadBody,
            Event::WaitForLongUploadBodySize,
            Event::ReadFirstByteOfLongUploadBody,
            Event::StartReadLongUploadBody,
            Event::WaitForLongUploadBodySize,
            Event::ReadLongUploadBody,
            Event::ReceivedResponse,
            Event::ResponseComplete,
            Event::BodyBufferClosed,
        ]);
        let (helper, factory) = fx.helper_with_factory(
            mock.clone(),
            case,
            request_with_method("foo://bar/", b"POST"),
        );
        attach_string(&helper, long);
        let start_helper = helper.clone();
        mock.run_test(
            &fx.queue,
            &parked,
            move || Helper::start(&start_helper, factory, None),
            true,
        );
        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        if !case.is_headers_only() {
            assert_eq!(Some(Vec::new()), helper.borrow().response_body, "{case:?}");
        }
    });
}
