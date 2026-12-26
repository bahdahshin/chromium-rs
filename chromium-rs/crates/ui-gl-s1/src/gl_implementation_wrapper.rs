// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_implementation_wrapper.h`: wraps a GL API with its tracing and
//! logging variants when the command line asks for them.
//!
//! The C++ template takes the tracing and logging classes as parameters. Here
//! the caller passes closures that wrap the API. Each closure takes the API it
//! wraps, and returns the wrapper, so the wrapper owns the whole chain. The C++
//! class caches the switch values in statics on first use. This port reads them
//! on each construction.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;

use crate::gl_switches::{ENABLE_GPU_SERVICE_LOGGING, ENABLE_GPU_SERVICE_TRACING};

/// The real GL API with its tracing and logging variants, if enabled. `Api` is
/// the GL API trait of the caller.
///
/// The API is shared through `Rc`, so that the context can keep the same API
/// for its current GL state. C++ uses a `unique_ptr` and a raw pointer.
pub struct GlImplementationWrapper<Api: ?Sized> {
    gl_api: Rc<Api>,
}

impl<Api: ?Sized> GlImplementationWrapper<Api> {
    /// Wraps `real_gl`. `make_trace` adds the tracing API, and `make_log` adds
    /// the logging API. Each is used only if its switch is set in
    /// `command_line`. Tracing is applied first, so logging sees the traced
    /// API, as in C++.
    pub fn new(
        real_gl: Box<Api>,
        command_line: &CommandLine,
        make_trace: impl FnOnce(Box<Api>) -> Box<Api>,
        make_log: impl FnOnce(Box<Api>) -> Box<Api>,
    ) -> Self {
        let mut gl_api: Box<Api> = real_gl;
        if command_line.has_switch(ENABLE_GPU_SERVICE_TRACING) {
            gl_api = make_trace(gl_api);
        }
        if command_line.has_switch(ENABLE_GPU_SERVICE_LOGGING) {
            gl_api = make_log(gl_api);
        }
        Self {
            gl_api: Rc::from(gl_api),
        }
    }

    /// The API that the GL calls go to: the outermost wrapper.
    pub fn api(&self) -> &Api {
        &self.gl_api
    }

    /// The same API as [`GlImplementationWrapper::api`], as a shared pointer.
    pub fn api_rc(&self) -> Rc<Api> {
        Rc::clone(&self.gl_api)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    trait Api {
        fn name(&self) -> String;
    }

    struct Real;

    impl Api for Real {
        fn name(&self) -> String {
            "real".to_owned()
        }
    }

    struct Wrapper {
        label: &'static str,
        inner: Box<dyn Api>,
    }

    impl Api for Wrapper {
        fn name(&self) -> String {
            format!("{}({})", self.label, self.inner.name())
        }
    }

    fn wrap(
        label: &'static str,
        log: Rc<RefCell<Vec<&'static str>>>,
    ) -> impl FnOnce(Box<dyn Api>) -> Box<dyn Api> {
        move |inner| {
            log.borrow_mut().push(label);
            Box::new(Wrapper { label, inner })
        }
    }

    #[test]
    fn switches_choose_the_wrappers_and_tracing_is_innermost() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut both = CommandLine::from_argv(["test"]);
        both.append_switch(ENABLE_GPU_SERVICE_TRACING, "");
        both.append_switch(ENABLE_GPU_SERVICE_LOGGING, "");
        let wrapper: GlImplementationWrapper<dyn Api> = GlImplementationWrapper::new(
            Box::new(Real),
            &both,
            wrap("trace", Rc::clone(&log)),
            wrap("log", Rc::clone(&log)),
        );
        assert_eq!(wrapper.api().name(), "log(trace(real))");
        assert_eq!(*log.borrow(), ["trace", "log"]);
    }

    #[test]
    fn without_switches_the_real_api_is_used() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let plain = CommandLine::from_argv(["test"]);
        let wrapper: GlImplementationWrapper<dyn Api> = GlImplementationWrapper::new(
            Box::new(Real),
            &plain,
            wrap("trace", Rc::clone(&log)),
            wrap("log", Rc::clone(&log)),
        );
        assert_eq!(wrapper.api().name(), "real");
        assert!(log.borrow().is_empty());
    }
}
