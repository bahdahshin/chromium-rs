// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the progress-callback tests of `simple_url_loader_unittest.cc`.
//! Uploads report their progress through the scripted server, which sends
//! `OnUploadProgress` as it reads the body, as the network service does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::event_tests::parking_fixture;
use super::matrix_tests::{for_each_case, request_with_method, response_size_reply, Case, Fixture};
use super::mock_loader::{Event, MockConfig, MockFactory};
use super::scripted_server::{DownloadType, Helper};
use super::upload_tests::{
    assert_body, assert_ok, attach_string, long_upload_body, long_upload_body_of_size,
    upload_script, with_loader,
};
use super::URLLoaderFactory;

/// `kResponseSize` of the C++ tests: 512 KiB.
const RESPONSE_SIZE: usize = 512 * 1024;

/// `IsDownloadTypeToFile`: the download is written to a file.
fn is_download_to_file(case: Case) -> bool {
    matches!(
        case.download_type,
        DownloadType::ToFile | DownloadType::ToTempFile
    )
}

/// `CreateHelperForURL` of a GET of `url`.
fn get_helper(
    fx: &Fixture,
    case: Case,
    url: &str,
) -> (Rc<RefCell<Helper>>, Option<Rc<dyn URLLoaderFactory>>) {
    fx.helper_with_request(case, request_with_method(url, b"GET"))
}

/// `DownloadProgressCallbackIncremental`: the progress of a download that is not
/// complete is reported for each body read.
#[test]
fn download_progress_callback_incremental() {
    for_each_case(true, |case| {
        let (fx, parked) = parking_fixture(case);
        let mock = MockFactory::new(MockConfig::for_case(case), Vec::new());
        mock.add_events(&[
            Event::ReceivedResponse,
            Event::BodyDataRead,
            Event::BodyDataRead,
        ]);
        let (helper, factory) = fx.helper_with_factory(
            mock.clone(),
            case,
            request_with_method("foo://bar/", b"GET"),
        );
        let progress = Rc::new(RefCell::new(Vec::new()));
        let seen = progress.clone();
        with_loader(&helper, |loader| {
            loader.set_on_download_progress_callback(Rc::new(move |current: u64| {
                seen.borrow_mut().push(current);
            }));
        });
        let start_helper = helper.clone();
        // The request does not complete, so the queue is only run until it is idle.
        mock.run_test(
            &fx.queue,
            &parked,
            move || Helper::start(&start_helper, factory, None),
            false,
        );
        if case.is_headers_only() {
            assert!(progress.borrow().is_empty(), "{case:?}");
        } else {
            // The request does not complete, so every in-progress report arrives.
            assert_eq!(vec![1, 2], *progress.borrow(), "{case:?}");
        }
        // Clean the file up: `DestroySimpleURLLoader()`.
        helper.borrow().loader.borrow_mut().take();
        fx.wait();
    });
}

/// `OnDownloadProgressCallback`: the progress reaches the size of the body.
#[test]
fn on_download_progress_callback() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| response_size_reply(RESPONSE_SIZE));
        let (helper, factory) = get_helper(&fx, case, "https://example.com/response-size");
        let progress = Rc::new(Cell::new(0u64));
        let seen = progress.clone();
        with_loader(&helper, |loader| {
            loader.set_on_download_progress_callback(Rc::new(move |current: u64| {
                assert!(current >= seen.get(), "progress does not go back");
                seen.set(current);
            }));
        });
        fx.run(&helper, factory);
        if case.is_headers_only() {
            assert_eq!(0, progress.get(), "{case:?}");
        } else {
            assert_eq!(RESPONSE_SIZE as u64, progress.get(), "{case:?}");
        }
    });
}

/// Deleting the loader in the download progress callback is safe: the first
/// invocation.
#[test]
fn delete_in_download_progress_callback() {
    for_each_case(true, |case| {
        if case.is_headers_only() {
            // There is no progress callback to delete anything in.
            return;
        }
        let fx = Fixture::new(case, |_| response_size_reply(RESPONSE_SIZE));
        let (helper, factory) = get_helper(&fx, case, "https://example.com/response-size");
        let slot = helper.borrow().loader.clone();
        let destroy = slot.clone();
        with_loader(&helper, |loader| {
            loader.set_on_download_progress_callback(Rc::new(move |_current: u64| {
                // Destroys the loader from its own callback.
                destroy.borrow_mut().take();
            }));
        });
        fx.start(&helper, factory);
        fx.wait();
        assert!(slot.borrow().is_none(), "{case:?}");
    });
}

/// Deleting the loader in the download progress callback is safe: the
/// invocation that reports the completed body.
#[test]
fn delete_in_download_progress_callback2() {
    for_each_case(true, |case| {
        if case.is_headers_only() {
            // There is no progress callback to delete anything in.
            return;
        }
        let fx = Fixture::new(case, |_| response_size_reply(RESPONSE_SIZE));
        let (helper, factory) = get_helper(&fx, case, "https://example.com/response-size");
        let slot = helper.borrow().loader.clone();
        let destroy = slot.clone();
        let reported_size = Rc::new(Cell::new(0u64));
        let reported = reported_size.clone();
        with_loader(&helper, |loader| {
            loader.set_on_download_progress_callback(Rc::new(move |current: u64| {
                if current == RESPONSE_SIZE as u64 {
                    reported.set(current);
                    destroy.borrow_mut().take();
                }
            }));
        });
        fx.start(&helper, factory);
        fx.wait();
        assert_eq!(RESPONSE_SIZE as u64, reported_size.get(), "{case:?}");
        assert!(slot.borrow().is_none(), "{case:?}");
    });
}

/// `OnUploadProgressCallback`: the progress increases to the size of the body.
#[test]
fn on_upload_progress_callback() {
    for_each_case(false, |case| {
        // The C++ test uses a body of 31 MiB unless the download is a file.
        let long = if is_download_to_file(case) {
            long_upload_body()
        } else {
            long_upload_body_of_size(31 * 1024 * 1024)
        };
        let size = long.len() as u64;
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) = fx.helper_with_request(
            case,
            request_with_method("https://example.com/echo", b"POST"),
        );
        attach_string(&helper, long.clone());
        let progress = Rc::new(Cell::new(0u64));
        let seen = progress.clone();
        with_loader(&helper, |loader| {
            loader.set_on_upload_progress_callback(Rc::new(move |current: u64, total: u64| {
                assert!(current > seen.get(), "progress increases");
                assert!(total >= current, "progress is within the body");
                seen.set(current);
            }));
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_eq!(size, progress.get(), "{case:?}");
        assert_body(&helper, case, &long);
    });
}

/// Deleting the loader in the upload progress callback is safe.
#[test]
fn delete_in_on_upload_progress_callback() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) = fx.helper_with_request(
            case,
            request_with_method("https://example.com/echo", b"POST"),
        );
        attach_string(&helper, long_upload_body());
        let slot = helper.borrow().loader.clone();
        let destroy = slot.clone();
        with_loader(&helper, |loader| {
            loader.set_on_upload_progress_callback(Rc::new(move |_current: u64, _total: u64| {
                // Destroys the loader from its own callback.
                destroy.borrow_mut().take();
            }));
        });
        fx.start(&helper, factory);
        fx.wait();
        assert!(slot.borrow().is_none(), "{case:?}");
    });
}
