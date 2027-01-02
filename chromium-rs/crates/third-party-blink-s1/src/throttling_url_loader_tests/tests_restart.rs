// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::fixture::*;
use std::rc::Rc;

use chromium_base::task::RunLoop;
use url_parse_s1::gurl;

use crate::url_loader_throttle::RestartWithURLReset;

// Call RestartWithURLReset() from a single throttle while processing
// BeforeWillProcessResponse(), and verify that it restarts with the original
// URL.
#[test]
fn restart_with_url_reset() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    let run_loop3 = RunLoop::default();
    let quit3 = run_loop3.quit_closure();

    // URL for internal redirect.
    let modified_url = gurl("http://www.example.uk.com");
    fx.throttle().set_modify_url_in_will_start(modified_url);

    fx.factory
        .state
        .set_on_create_loader_and_start(move |_url_request| quit1());

    // Set the client to actually follow redirects to allow URL resetting to
    // occur.
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(Default::default(), None);
    });

    fx.create_loader_and_start(None);
    run(&fx.queue, &run_loop1);

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());
    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
    assert_eq!(0, fx.throttle().before_will_process_response_called());
    assert_eq!(0, fx.throttle().will_process_response_called());

    // Restart the request with URL reset when processing
    // BeforeWillProcessResponse().
    fx.throttle()
        .set_before_will_process_response_callback(before_callback(
            |_delegate, restart_with_url_reset| {
                *restart_with_url_reset = RestartWithURLReset(true);
            },
        ));

    // The next time we intercept CreateLoaderAndStart() should be for the
    // restarted request.
    fx.factory
        .state
        .set_on_create_loader_and_start(move |_url_request| quit2());

    fx.factory.state.notify_client_on_receive_response();
    run(&fx.queue, &run_loop2);

    assert_eq!(2, fx.factory.state.create_loader_and_start_called());
    assert_eq!(1, fx.throttle().before_will_process_response_called());
    assert_eq!(0, fx.throttle().will_process_response_called());

    // Now that the restarted request has been made, clear
    // BeforeWillProcessResponse() so it doesn't restart the request yet again.
    fx.throttle()
        .set_before_will_process_response_callback(None);

    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit3();
    });

    // Complete the response.
    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop3);

    let throttle = fx.throttle();
    assert_eq!(2, fx.factory.state.create_loader_and_start_called());
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(2, throttle.will_redirect_request_called());
    assert_eq!(2, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());
    assert_eq!(throttle.observed_response_url(), request_url());
}

// Call RestartWithURLReset() from multiple throttles while processing
// BeforeWillProcessResponse(). Ensures that the request is restarted exactly
// once with the original URL.
#[test]
fn multiple_restart_with_url_reset() {
    let mut fx = Fixture::new();
    // Create two additional throttles for a total of 3, and keep local
    // references to all of them.
    let throttles = vec![fx.throttle(), add_throttle(&mut fx), add_throttle(&mut fx)];
    assert_eq!(3, throttles.len());

    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    let run_loop3 = RunLoop::default();
    let quit3 = run_loop3.quit_closure();

    // URL for internal redirect.
    let modified_url = gurl("http://www.example.uk.com");
    fx.throttle().set_modify_url_in_will_start(modified_url);

    fx.factory
        .state
        .set_on_create_loader_and_start(move |_url_request| quit1());

    // Set the client to actually follow redirects to allow URL resetting to
    // occur.
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(Default::default(), None);
    });

    fx.create_loader_and_start(None);
    run(&fx.queue, &run_loop1);

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());
    for throttle in &throttles {
        assert_eq!(1, throttle.will_start_request_called());
        assert_eq!(1, throttle.will_redirect_request_called());
        assert_eq!(0, throttle.before_will_process_response_called());
        assert_eq!(0, throttle.will_process_response_called());
    }

    // Have two of the three throttles restart with URL reset when processing
    // BeforeWillProcessResponse().
    for throttle in [&throttles[0], &throttles[2]] {
        throttle.set_before_will_process_response_callback(before_callback(
            |_delegate, restart_with_url_reset| {
                *restart_with_url_reset = RestartWithURLReset(true);
            },
        ));
    }

    // The next time we intercept CreateLoaderAndStart() should be for the
    // restarted request.
    fx.factory
        .state
        .set_on_create_loader_and_start(move |_url_request| quit2());

    fx.factory.state.notify_client_on_receive_response();
    run(&fx.queue, &run_loop2);

    assert_eq!(2, fx.factory.state.create_loader_and_start_called());
    for throttle in [&throttles[0], &throttles[2]] {
        assert_eq!(1, throttle.before_will_process_response_called());
        assert_eq!(0, throttle.will_process_response_called());
    }

    // Now that the restarted request has been made, clear
    // BeforeWillProcessResponse() so it doesn't restart the request yet again.
    for throttle in &throttles {
        throttle.set_before_will_process_response_callback(None);
    }

    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit3();
    });

    // Complete the response.
    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop3);

    assert_eq!(2, fx.factory.state.create_loader_and_start_called());
    for throttle in &throttles {
        assert_eq!(1, throttle.will_start_request_called());
        assert_eq!(2, throttle.will_redirect_request_called());
        assert_eq!(2, throttle.before_will_process_response_called());
        assert_eq!(1, throttle.will_process_response_called());
        assert_eq!(throttles[0].observed_response_url(), request_url());
    }
}

// Test restarts from "BeforeWillRedirectRequest".
#[test]
fn restart_with_url_reset_before_will_redirect_request() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();

    // URL for internal redirect.
    let modified_url = gurl("http://www.example.uk.com");
    fx.throttle().set_modify_url_in_will_start(modified_url);

    // When we intercept CreateLoaderAndStart() it is for the restarted request
    // already.
    fx.factory
        .state
        .set_on_create_loader_and_start(move |_url_request| quit1());

    // Set the client to actually follow redirects to allow URL resetting to
    // occur.
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(Default::default(), None);
    });

    // Restart the request with URL reset when processing
    // BeforeWillRedirectRequest().
    fx.throttle()
        .set_before_will_redirect_request_callback(|_delegate, restart_with_url_reset| {
            *restart_with_url_reset = RestartWithURLReset(true);
        });

    fx.create_loader_and_start(None);
    run(&fx.queue, &run_loop1);

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());
    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(2, fx.throttle().before_will_redirect_request_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
    assert_eq!(0, fx.throttle().before_will_process_response_called());
    assert_eq!(0, fx.throttle().will_process_response_called());

    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit2();
    });

    // Complete the response.
    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop2);

    let throttle = fx.throttle();
    assert_eq!(1, fx.factory.state.create_loader_and_start_called());
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(2, throttle.before_will_redirect_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());
    assert_eq!(throttle.observed_response_url(), request_url());
}
