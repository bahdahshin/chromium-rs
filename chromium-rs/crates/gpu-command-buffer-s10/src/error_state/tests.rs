// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `error_state.rs`. The C++ has no unit test for it, so these are
//! derived from the C++ code. `GLES2Util` is a small fake with the bits of
//! `gles2_cmd_utils.cc` that these tests use.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use super::{
    create, format_g, ErrorState, ErrorStateClient, ErrorStateImpl, GlErrorLogger, GlErrorSource,
    Gles2Util, GL_CONTEXT_LOST_KHR, GL_INVALID_ENUM, GL_NO_ERROR, GL_OUT_OF_MEMORY,
};

const GL_INVALID_VALUE: u32 = 0x0501;
const GL_INVALID_OPERATION: u32 = 0x0502;

#[derive(Default)]
struct FakeClient {
    context_lost: Cell<u32>,
    out_of_memory: Cell<u32>,
}

impl ErrorStateClient for FakeClient {
    fn on_context_lost_error(&self) {
        self.context_lost.set(self.context_lost.get() + 1);
    }

    fn on_out_of_memory_error(&self) {
        self.out_of_memory.set(self.out_of_memory.get() + 1);
    }
}

/// The driver: `glGetError` pops the queued errors. `current` is false when
/// no context is bound.
struct FakeDriver {
    current: Cell<bool>,
    queued: RefCell<VecDeque<u32>>,
    queries: Cell<u32>,
}

impl FakeDriver {
    fn new(current: bool, errors: &[u32]) -> Self {
        Self {
            current: Cell::new(current),
            queued: RefCell::new(errors.iter().copied().collect()),
            queries: Cell::new(0),
        }
    }
}

impl GlErrorSource for FakeDriver {
    fn current_gl_get_error(&self) -> Option<u32> {
        if !self.current.get() {
            return None;
        }
        self.queries.set(self.queries.get() + 1);
        Some(self.queued.borrow_mut().pop_front().unwrap_or(GL_NO_ERROR))
    }
}

#[derive(Default)]
struct FakeLogger {
    messages: RefCell<Vec<String>>,
}

impl GlErrorLogger for FakeLogger {
    fn log_message(&self, _filename: &str, _line: i32, message: &str) {
        self.messages.borrow_mut().push(message.to_string());
    }
}

/// `GLES2Util` with the error bits of `gles2_cmd_utils.cc`: the bit of an error
/// is its position among the errors that can be set.
struct FakeGles2Util;

const ERRORS_BY_BIT: [u32; 4] = [
    GL_INVALID_ENUM,
    GL_INVALID_VALUE,
    GL_INVALID_OPERATION,
    GL_OUT_OF_MEMORY,
];

impl Gles2Util for FakeGles2Util {
    fn gl_error_bit_to_gl_error(&self, mask: u32) -> u32 {
        ERRORS_BY_BIT
            .get(mask.trailing_zeros() as usize)
            .copied()
            .unwrap_or(GL_NO_ERROR)
    }

    fn gl_error_to_error_bit(&self, error: u32) -> u32 {
        ERRORS_BY_BIT
            .iter()
            .position(|&known| known == error)
            .map_or(0, |index| 1 << index)
    }

    fn get_string_enum(&self, value: u32) -> String {
        match value {
            GL_NO_ERROR => "GL_NO_ERROR".to_string(),
            GL_INVALID_ENUM => "GL_INVALID_ENUM".to_string(),
            GL_INVALID_VALUE => "GL_INVALID_VALUE".to_string(),
            GL_INVALID_OPERATION => "GL_INVALID_OPERATION".to_string(),
            GL_OUT_OF_MEMORY => "GL_OUT_OF_MEMORY".to_string(),
            GL_CONTEXT_LOST_KHR => "GL_CONTEXT_LOST_KHR".to_string(),
            other => format!("0x{other:04X}"),
        }
    }
}

struct Fixture {
    client: FakeClient,
    logger: FakeLogger,
    driver: FakeDriver,
    gles2: FakeGles2Util,
}

impl Fixture {
    fn new(current: bool, errors: &[u32]) -> Self {
        Self {
            client: FakeClient::default(),
            logger: FakeLogger::default(),
            driver: FakeDriver::new(current, errors),
            gles2: FakeGles2Util,
        }
    }

    fn state(&self, check_real_gl_errors: bool) -> ErrorStateImpl<'_> {
        create(
            &self.client,
            &self.logger,
            &self.driver,
            &self.gles2,
            check_real_gl_errors,
        )
    }
}

#[test]
fn set_gl_error_is_returned_once_by_get_gl_error() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error("file.cc", 10, GL_INVALID_ENUM, "glFoo", Some("bad"));
    assert_eq!(state.get_gl_error(), GL_INVALID_ENUM);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
}

#[test]
fn set_gl_error_logs_and_keeps_the_last_message() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error("file.cc", 10, GL_INVALID_ENUM, "glFoo", Some("bad"));
    assert_eq!(state.last_error(), "bad");
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        ["GL ERROR :GL_INVALID_ENUM : glFoo: bad"]
    );
}

#[test]
fn set_gl_error_without_message_does_not_log() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error("file.cc", 10, GL_INVALID_VALUE, "glFoo", None);
    assert!(fixture.logger.messages.borrow().is_empty());
    assert_eq!(state.get_gl_error(), GL_INVALID_VALUE);
}

#[test]
fn out_of_memory_notifies_the_client() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error("file.cc", 10, GL_OUT_OF_MEMORY, "glFoo", Some("oom"));
    assert_eq!(fixture.client.out_of_memory.get(), 1);
}

#[test]
fn real_context_lost_is_reported_and_hidden() {
    let fixture = Fixture::new(true, &[GL_CONTEXT_LOST_KHR]);
    let mut state = fixture.state(true);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
    assert_eq!(fixture.client.context_lost.get(), 1);
}

#[test]
fn real_errors_are_not_queried_without_a_context() {
    let fixture = Fixture::new(false, &[GL_INVALID_VALUE]);
    let mut state = fixture.state(true);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
    assert_eq!(fixture.driver.queries.get(), 0);
}

#[test]
fn real_errors_are_not_queried_when_not_checked() {
    let fixture = Fixture::new(true, &[GL_INVALID_VALUE]);
    let mut state = fixture.state(false);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
    assert_eq!(fixture.driver.queries.get(), 0);
}

#[test]
fn real_error_is_returned_before_the_wrapped_one() {
    let fixture = Fixture::new(true, &[GL_INVALID_VALUE]);
    let mut state = fixture.state(true);
    state.set_gl_error("file.cc", 1, GL_INVALID_ENUM, "glFoo", None);
    assert_eq!(state.get_gl_error(), GL_INVALID_VALUE);
    assert_eq!(state.get_gl_error(), GL_INVALID_ENUM);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
}

#[test]
fn invalid_enum_names_the_label_and_the_value() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error_invalid_enum("file.cc", 3, "glBar", GL_INVALID_VALUE, "target");
    assert_eq!(state.get_gl_error(), GL_INVALID_ENUM);
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        ["GL ERROR :GL_INVALID_ENUM : glBar: target was GL_INVALID_VALUE"]
    );
}

#[test]
fn invalid_parami_names_enum_params_when_the_error_is_invalid_enum() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error_invalid_parami(
        "file.cc",
        3,
        GL_INVALID_ENUM,
        "glP",
        GL_INVALID_OPERATION,
        0x0501,
    );
    state.set_gl_error_invalid_parami(
        "file.cc",
        4,
        GL_INVALID_VALUE,
        "glP",
        GL_INVALID_OPERATION,
        7,
    );
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        [
            "GL ERROR :GL_INVALID_ENUM : glP: trying to set GL_INVALID_OPERATION to GL_INVALID_VALUE",
            "GL ERROR :GL_INVALID_VALUE : glP: trying to set GL_INVALID_OPERATION to 7",
        ]
    );
}

#[test]
fn invalid_paramf_formats_the_value_as_printf_g() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    state.set_gl_error_invalid_paramf(
        "file.cc",
        3,
        GL_INVALID_VALUE,
        "glP",
        GL_INVALID_OPERATION,
        0.5,
    );
    state.set_gl_error_invalid_paramf(
        "file.cc",
        4,
        GL_INVALID_VALUE,
        "glP",
        GL_INVALID_OPERATION,
        1.0e-5,
    );
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        [
            "GL ERROR :GL_INVALID_VALUE : glP: trying to set GL_INVALID_OPERATION to 0.5",
            "GL ERROR :GL_INVALID_VALUE : glP: trying to set GL_INVALID_OPERATION to 1E-05",
        ]
    );
}

#[test]
fn format_g_matches_printf_g() {
    assert_eq!(format_g(100.0), "100");
    assert_eq!(format_g(0.0), "0");
    assert_eq!(format_g(-0.0), "-0");
    assert_eq!(format_g(123_456_789.0), "1.23457E+08");
    assert_eq!(format_g(0.0001), "0.0001");
    assert_eq!(format_g(1.5), "1.5");
    assert_eq!(format_g(f64::INFINITY), "INF");
    assert_eq!(format_g(f64::NEG_INFINITY), "-INF");
    assert_eq!(format_g(f64::NAN), "NAN");
}

#[test]
fn peek_gl_error_returns_and_records_the_real_error() {
    let fixture = Fixture::new(true, &[GL_INVALID_OPERATION]);
    let mut state = fixture.state(true);
    assert_eq!(
        state.peek_gl_error("file.cc", 1, "glFoo"),
        GL_INVALID_OPERATION
    );
    assert_eq!(state.get_gl_error(), GL_INVALID_OPERATION);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
    // A message of "" is still logged, as the C++ passes an empty string.
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        ["GL ERROR :GL_INVALID_OPERATION : glFoo: "]
    );
}

#[test]
fn copy_real_gl_errors_moves_all_pending_errors() {
    let fixture = Fixture::new(true, &[GL_INVALID_VALUE, GL_INVALID_ENUM]);
    let mut state = fixture.state(true);
    state.copy_real_gl_errors_to_wrapper("file.cc", 1, "glFoo");
    assert_eq!(fixture.logger.messages.borrow().len(), 2);
    assert_eq!(state.get_gl_error(), GL_INVALID_ENUM);
    assert_eq!(state.get_gl_error(), GL_INVALID_VALUE);
    assert_eq!(state.get_gl_error(), GL_NO_ERROR);
}

#[test]
fn clear_real_gl_errors_consumes_context_lost_and_out_of_memory() {
    let fixture = Fixture::new(true, &[GL_CONTEXT_LOST_KHR, GL_OUT_OF_MEMORY]);
    let mut state = fixture.state(true);
    state.clear_real_gl_errors("file.cc", 1, "glFoo");
    assert!(fixture.logger.messages.borrow().is_empty());
    assert_eq!(fixture.driver.queries.get(), 3);
}

#[test]
#[should_panic(expected = "GL error 1281 was unhandled.")]
fn clear_real_gl_errors_panics_on_an_unhandled_error() {
    let fixture = Fixture::new(true, &[GL_INVALID_VALUE]);
    let mut state = fixture.state(true);
    state.clear_real_gl_errors("file.cc", 1, "glFoo");
}

#[test]
fn macros_pass_the_location_of_the_call() {
    let fixture = Fixture::new(false, &[]);
    let mut state = fixture.state(true);
    crate::set_gl_error!(&mut state, GL_INVALID_ENUM, "glMacro", "message");
    assert_eq!(
        fixture.logger.messages.borrow().as_slice(),
        ["GL ERROR :GL_INVALID_ENUM : glMacro: message"]
    );
}
