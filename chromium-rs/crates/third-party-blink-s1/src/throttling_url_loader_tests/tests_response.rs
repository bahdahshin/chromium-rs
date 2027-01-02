// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::fixture::*;
use std::rc::Rc;

use chromium_base::task::RunLoop;
use url_parse_s1::Url as UrlDeps;

use crate::url_loader_throttle::UrlLoaderThrottleDelegate;

#[test]
fn cancel_before_response() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_process_response_callback(|delegate, _defer| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn delete_before_response() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.throttle()
        .set_will_process_response_callback(move |_delegate, _defer| {
            reset_loader(&shared);
            quit();
        });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop);

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

#[test]
fn cancel_before_will_process_response() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_before_will_process_response_callback(before_callback(|delegate, _restart| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
        }));
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());
    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn delete_before_will_process_response() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.throttle()
        .set_before_will_process_response_callback(before_callback(move |_delegate, _restart| {
            reset_loader(&shared);
            quit();
        }));

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop);

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

#[test]
fn defer_before_response() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.throttle()
        .set_will_process_response_callback(move |_delegate, defer| {
            *defer = true;
            quit1();
        });

    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_UNEXPECTED, error);
        quit2();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop1);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    fx.factory.state.notify_client_on_complete(ERR_UNEXPECTED);

    let run_loop3 = RunLoop::default();
    let _ = run_loop3.quit_closure();
    fx.queue.run_until_idle();

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());

    throttle.delegate().resume();
    run(&fx.queue, &run_loop2);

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
fn messages_held_during_a_deferral_keep_their_order() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.throttle()
        .set_will_process_response_callback(move |_delegate, defer| {
            *defer = true;
            quit1();
        });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();
    run(&fx.queue, &run_loop1);

    // The transfer update arrives while the response is deferred, and is held.
    fx.factory.state.notify_client_on_transfer_size_updated(7);
    fx.queue.run_until_idle();
    assert!(fx.client.events().is_empty());

    // The completion is received after the resume has been requested, but
    // before the held transfer update is delivered. It must still come last.
    fx.factory.state.notify_client_on_complete(OK);
    fx.throttle().delegate().resume();
    fx.queue.run_until_idle();

    assert_eq!(
        vec![
            "response".to_string(),
            "transfer:7".to_string(),
            "complete".to_string()
        ],
        fx.client.events()
    );
}

#[test]
fn pipe_closure() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ABORTED, error);
        quit();
    });

    fx.create_loader_and_start(None);

    fx.factory.state.close_client_pipe();

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn resume_no_op_if_not_deferred() {
    let mut fx = Fixture::new();
    let resume_callback = |delegate: &dyn UrlLoaderThrottleDelegate, _defer: &mut bool| {
        delegate.resume();
        delegate.resume();
    };
    fx.throttle()
        .set_will_start_request_callback(resume_callback);
    fx.throttle()
        .set_will_process_response_callback(resume_callback);
    fx.throttle()
        .set_will_redirect_request_callback(|delegate, _defer, _headers_update_params| {
            delegate.resume();
            delegate.resume();
        });

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(OK, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();
    fx.factory.state.notify_client_on_receive_response();
    fx.factory.state.notify_client_on_complete(OK);

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &redirect_url()));

    assert_eq!(1, fx.client.on_received_response_called());
    assert_eq!(1, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn cancel_no_op_if_already_canceled() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_start_request_callback(|delegate, _defer| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
            delegate.cancel_with_error(ERR_UNEXPECTED, "");
        });

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.throttle()
        .delegate()
        .cancel_with_error(ERR_INVALID_ARGUMENT, "");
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
fn resume_no_op_if_already_canceled() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_process_response_callback(|delegate, _defer| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
            delegate.resume();
        });

    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit1();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop1);

    fx.throttle().delegate().resume();

    // The run loop of the C++ test only drains the queue.
    fx.queue.run_until_idle();

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn destroying_throttling_url_loader_in_delegate_call_response() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.throttle()
        .set_will_process_response_callback(move |_delegate, defer| {
            *defer = true;
            quit1();
        });

    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_response_callback(move || {
        // Destroy the ThrottlingURLLoader while inside a delegate call from a
        // throttle.
        destroy_loader(&shared);

        // The throttle should stay alive.
        assert!(throttle_alive(&shared));

        quit2();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_response();

    run(&fx.queue, &run_loop1);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(0, throttle.will_redirect_request_called());
    assert_eq!(1, throttle.before_will_process_response_called());
    assert_eq!(1, throttle.will_process_response_called());

    assert!(throttle
        .observed_response_url()
        .equals_ignoring_ref(&UrlDeps::default(), &request_url()));

    throttle.delegate().resume();
    // The test holds no reference to the throttle after this point.
    drop(throttle);
    run(&fx.queue, &run_loop2);

    // The ThrottlingURLLoader should be gone.
    assert!(fx.shared.loader.borrow().is_none());
    // The throttle should stay alive and destroyed later.
    assert!(throttle_alive(&fx.shared));

    fx.queue.run_until_idle();
    assert!(!throttle_alive(&fx.shared));
}

// Regression test for crbug.com/833292.
#[test]
fn destroying_throttling_url_loader_in_delegate_call_redirect() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.throttle()
        .set_will_redirect_request_callback(move |_delegate, defer, _headers| {
            *defer = true;
            quit1();
        });

    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        // Destroy the ThrottlingURLLoader while inside a delegate call from a
        // throttle.
        destroy_loader(&shared);

        // The throttle should stay alive.
        assert!(throttle_alive(&shared));

        quit2();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop1);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    throttle.delegate().resume();
    // The test holds no reference to the throttle after this point.
    drop(throttle);
    run(&fx.queue, &run_loop2);

    // The ThrottlingURLLoader should be gone.
    assert!(fx.shared.loader.borrow().is_none());
    // The throttle should stay alive and destroyed later.
    assert!(throttle_alive(&fx.shared));

    fx.queue.run_until_idle();
    assert!(!throttle_alive(&fx.shared));
}
