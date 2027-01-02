// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::fixture::*;
use std::rc::Rc;

use chromium_base::task::RunLoop;
use url_parse_s1::{gurl, Url as UrlDeps};

#[test]
fn cancel_before_start() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_start_request_callback(|delegate, _defer| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn delete_before_start() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.throttle()
        .set_will_start_request_callback(move |_delegate, _defer| {
            reset_loader(&shared);
            quit();
        });

    fx.create_loader_and_start(None);
    run(&fx.queue, &run_loop);

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

#[test]
fn defer_before_start() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_start_request_callback(|_delegate, defer| {
            *defer = true;
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit();
    });

    fx.create_loader_and_start(None);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());

    throttle.delegate().resume();
    fx.factory_flush();

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop);

    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    assert_eq!(1, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn modify_url_before_start() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_modify_url_in_will_start(gurl("http://example.org/foo"));

    fx.create_loader_and_start(None);

    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
}

#[test]
fn multiple_throttles_basic_support() {
    let mut fx = Fixture::new();
    let throttle2 = add_throttle(&mut fx);
    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(1, throttle2.will_start_request_called());
}

#[test]
fn block_with_one_of_multiple_throttles() {
    let mut fx = Fixture::new();
    let throttle2 = add_throttle(&mut fx);
    throttle2.set_will_start_request_callback(|_delegate, defer| {
        *defer = true;
    });

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit();
    });

    fx.create_loader_and_start(None);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle2.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle2.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle2.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());
    assert_eq!(0, throttle2.will_process_response_called());

    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());

    throttle2.delegate().resume();
    fx.factory_flush();

    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop);

    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle2.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle2.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle2.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());
    assert_eq!(1, throttle2.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));
    assert!(throttle2
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    assert_eq!(1, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn block_with_multiple_throttles() {
    let mut fx = Fixture::new();
    let throttle2 = add_throttle(&mut fx);

    // Defers a request on both throttles.
    fx.throttle()
        .set_will_start_request_callback(|_delegate, defer| {
            *defer = true;
        });
    throttle2.set_will_start_request_callback(|_delegate, defer| {
        *defer = true;
    });

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit();
    });

    fx.create_loader_and_start(None);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle2.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle2.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle2.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());
    assert_eq!(0, throttle2.will_process_response_called());

    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());

    throttle.delegate().resume();

    // Should still not have started, because |throttle2| still blocks the
    // request.
    fx.factory_flush();
    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    throttle2.delegate().resume();

    // Now it should have started.
    fx.factory_flush();
    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop);

    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle2.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle2.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle2.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());
    assert_eq!(1, throttle2.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));
    assert!(throttle2
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    assert_eq!(1, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}
