// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `simple_url_loader_unittest.cc` that delete the loader
//! while a request is in progress, or from one of its callbacks.

use std::cell::Cell;
use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use url_s2::gurl::GURL;

use super::event_tests::parking_fixture;
use super::matrix_tests::{for_each_case, request_with_method, Case, Fixture, ReadAndDiscard};
use super::mock_loader::{Event, MockConfig, MockFactory};
use super::scripted_server::{DownloadType, Helper, Reply};

/// `DeleteInOnResponseStartedCallback`: the loader is deleted in its
/// response-started callback, and the callback still gets valid parameters.
#[test]
fn delete_in_on_response_started_callback() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(200, b"Echo"));
        let (helper, factory) = fx.helper(case, "https://example.com/echo");
        let slot = helper.borrow().loader.clone();
        let called = Rc::new(Cell::new(false));
        let called_in_callback = called.clone();
        let destroy = slot.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_on_response_started_callback(Box::new(
                move |final_url: &GURL, _head: &URLResponseHead| {
                    // Delete the loader.
                    destroy.borrow_mut().take();
                    // The parameters are still valid after the deletion.
                    assert!(!final_url.spec().is_empty());
                    called_in_callback.set(true);
                },
            ));
        fx.start(&helper, factory);
        fx.wait();
        assert!(called.get(), "{case:?}");
        assert!(slot.borrow().is_none(), "{case:?}");
    });
}

/// `DeleteLoaderDuringRequestDestroysFile`: a body file that was created for a
/// request that is still in progress is removed when the loader is deleted.
/// The file stays when both pipes closed cleanly, which means success.
#[test]
fn delete_loader_during_request_destroys_file() {
    for body_data_read in [false, true] {
        for body_buffer_closed in [false, true] {
            for client_pipe_closed in [false, true] {
                // If both pipes were closed cleanly, the file is not deleted, as
                // that indicates success.
                if body_buffer_closed && client_pipe_closed {
                    continue;
                }
                let case = Case {
                    download_type: DownloadType::ToFile,
                    read_and_discard: ReadAndDiscard::Disabled,
                    adopt: false,
                };
                let (fx, parked) = parking_fixture(case);
                let mock = MockFactory::new(
                    MockConfig {
                        expect_read_and_discard_option: false,
                        read_and_discard: ReadAndDiscard::EnabledButIgnored,
                    },
                    Vec::new(),
                );
                let mut events = vec![Event::ReceivedResponse];
                if body_data_read {
                    events.push(Event::BodyDataRead);
                }
                if body_buffer_closed {
                    events.push(Event::BodyBufferClosed);
                }
                if client_pipe_closed {
                    events.push(Event::ClientPipeClosed);
                }
                mock.add_events(&events);
                let (helper, factory) = fx.helper_with_factory(
                    mock.clone(),
                    case,
                    request_with_method("foo://bar/", b"GET"),
                );
                let context = format!("{events:?}");
                let start_helper = helper.clone();
                // Run the events without waiting for the request to complete,
                // since the request hangs.
                mock.run_test(
                    &fx.queue,
                    &parked,
                    move || Helper::start(&start_helper, factory, None),
                    false,
                );
                // The destination file was created, and the request is in progress.
                let dest = fx.dir.join("foo");
                assert!(dest.exists(), "{context}");
                assert!(!helper.borrow().done(), "{context}");

                // Destroying the loader now posts a task that removes the file.
                helper.borrow().loader.borrow_mut().take();
                fx.wait();
                assert!(!dest.exists(), "{context}");
            }
        }
    }
}
