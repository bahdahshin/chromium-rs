// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/optimization_guide_internals/webui/optimization_guide_internals_page_handler_impl.{h,cc}`.
//!
//! The handler forwards the log messages of the profile logger, and of the
//! process-global logger when it is allowed, to the internals page. The page is
//! the mojom `Page` of `chromium_mojom`, reached through a `Remote`, so the
//! calls are queued on the task queue of the pipe, as the C++ `mojo::Remote`
//! queues them.
//!
//! The C++ `ScopedObservation`s are not stored here: the loggers keep `Weak`
//! references to their observers. The handler is the observer of the profile
//! logger, and a `GlobalLoggerObserver` is the observer of the global logger.
//! Dropping the handler therefore ends both observations, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::strings::is_string_utf8;
use chromium_base::time::Time;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::components::optimization_guide::optimization_guide_internals::webui::optimization_guide_internals::Page;
use components_optimization_guide_s1::optimization_guide_logger::{Observer, OptimizationGuideLogger};

/// `OptimizationGuideInternalsPageHandlerImpl::GlobalLoggerObserver`. It
/// observes the process-global logger while the callback allows it.
struct GlobalLoggerObserver {
    /// `handler_`. The handler owns this observer, so the handler is alive
    /// while the observer forwards messages.
    handler: Weak<OptimizationGuideInternalsPageHandlerImpl>,
    /// `allow_global_logs_callback_`.
    allow_global_logs_callback: Box<dyn Fn() -> bool>,
    /// The logger that is observed, as `observation_`. Set to `None` when the
    /// observation is reset.
    observation: RefCell<Option<Weak<OptimizationGuideLogger>>>,
    /// The observer as an `Rc<dyn Observer>`, to remove it from the logger.
    weak_self: Weak<Self>,
}

impl Observer for GlobalLoggerObserver {
    fn on_log_message_added(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &[u8],
    ) {
        if !(self.allow_global_logs_callback)() {
            // `observation_.Reset()`. The borrow ends before the logger is
            // called, since the logger is notifying its observers.
            let observation = self.observation.borrow_mut().take();
            let logger = observation.and_then(|logger| logger.upgrade());
            if let (Some(logger), Some(this)) = (logger, self.weak_self.upgrade()) {
                let this: Rc<dyn Observer> = this;
                logger.remove_observer(&this);
            }
            return;
        }
        if let Some(handler) = self.handler.upgrade() {
            handler.forward_log_message(event_time, log_source, source_file, source_line, message);
        }
    }
}

/// `optimization_guide_internals_page_handler_impl`: forwards the log messages to
/// the page.
pub struct OptimizationGuideInternalsPageHandlerImpl {
    /// `page_`.
    page: Remote<dyn Page>,
    /// `global_logger_observer_`.
    global_logger_observer: RefCell<Option<Rc<GlobalLoggerObserver>>>,
}

impl OptimizationGuideInternalsPageHandlerImpl {
    /// `OptimizationGuideInternalsPageHandlerImpl(page, profile_logger,
    /// global_logger, allow_global_logs_callback)`.
    ///
    /// The handler observes `profile_logger` when it is given. It observes
    /// `global_logger` only when that is given, a callback is given, and the
    /// callback allows it now. The handler is returned as an `Rc`, because the
    /// loggers observe it through an `Rc`.
    ///
    /// # Panics
    ///
    /// Panics if `global_logger` is the same logger as `profile_logger`, as the
    /// C++ `CHECK` does.
    pub fn new(
        page: PendingRemote<dyn Page>,
        profile_logger: Option<&Rc<OptimizationGuideLogger>>,
        global_logger: Option<&Rc<OptimizationGuideLogger>>,
        allow_global_logs_callback: Option<Box<dyn Fn() -> bool>>,
    ) -> Rc<Self> {
        if let (Some(global), Some(profile)) = (global_logger, profile_logger) {
            assert!(
                !Rc::ptr_eq(global, profile),
                "the global logger must not be the profile logger"
            );
        }

        let handler = Rc::new(Self {
            page: page.bind(),
            global_logger_observer: RefCell::new(None),
        });
        if let Some(profile_logger) = profile_logger {
            let observer: Rc<dyn Observer> = handler.clone();
            profile_logger.add_observer(&observer);
        }

        if let (Some(global_logger), Some(allow_global_logs_callback)) =
            (global_logger, allow_global_logs_callback)
        {
            if allow_global_logs_callback() {
                // `GlobalLoggerObserver`: `observation_.Observe(global_logger)`.
                let global_observer = Rc::new_cyclic(|weak_self| GlobalLoggerObserver {
                    handler: Rc::downgrade(&handler),
                    allow_global_logs_callback,
                    observation: RefCell::new(None),
                    weak_self: weak_self.clone(),
                });
                let observer: Rc<dyn Observer> = global_observer.clone();
                global_logger.add_observer(&observer);
                *global_observer.observation.borrow_mut() = Some(Rc::downgrade(global_logger));
                *handler.global_logger_observer.borrow_mut() = Some(global_observer);
            }
        }
        handler
    }

    /// `OnLogMessageAdded` of the handler: sends the message to the page.
    ///
    /// The page field is a mojom `string`, so a message or file name that is
    /// not UTF-8 is not sent.
    fn forward_log_message(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &[u8],
    ) {
        if !is_string_utf8(message) || !is_string_utf8(source_file.as_bytes()) {
            return;
        }
        let Ok(message) = String::from_utf8(message.to_vec()) else {
            return;
        };
        let source_file = source_file.to_owned();
        self.page.call(move |page| {
            page.on_log_message_added(
                event_time,
                log_source,
                source_file,
                i64::from(source_line),
                message,
            );
        });
    }
}

impl Observer for OptimizationGuideInternalsPageHandlerImpl {
    fn on_log_message_added(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &[u8],
    ) {
        self.forward_log_message(event_time, log_source, source_file, source_line, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_base::command_line::CommandLine;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};

    /// `FakeOptimizationGuideInternalsPage`: records the messages it receives.
    #[derive(Default)]
    struct FakeOptimizationGuideInternalsPage {
        messages: RefCell<Vec<String>>,
    }

    impl Page for FakeOptimizationGuideInternalsPage {
        fn on_log_message_added(
            &self,
            _event_time: Time,
            _log_source: LogSource,
            _source_file: String,
            _source_line: i64,
            message: String,
        ) {
            self.messages.borrow_mut().push(message);
        }
    }

    /// `OptimizationGuideInternalsPageHandlerImplTest`: the task queue stands in
    /// for the task environment, and the receiver of the fake page for its
    /// binding.
    struct Fixture {
        task_queue: TaskQueue,
        page: Rc<FakeOptimizationGuideInternalsPage>,
        receiver: Option<Receiver<dyn Page>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                task_queue: TaskQueue::default(),
                page: Rc::new(FakeOptimizationGuideInternalsPage::default()),
                receiver: None,
            }
        }

        /// `page.BindAndGetRemote()`.
        fn bind_and_get_remote(&mut self) -> PendingRemote<dyn Page> {
            let (remote, pending_receiver) = pipe::<dyn Page>(&self.task_queue);
            let page: Rc<dyn Page> = self.page.clone();
            self.receiver = Some(pending_receiver.bind(page));
            remote
        }

        fn messages(&self) -> Vec<String> {
            self.page.messages.borrow().clone()
        }
    }

    fn new_logger() -> Rc<OptimizationGuideLogger> {
        OptimizationGuideLogger::new(&CommandLine::from_argv(["chrome"]))
    }

    /// `LogMessage`: logs with the source of the test, as `__FILE__` and `__LINE__`.
    fn log_message(logger: &OptimizationGuideLogger, message: &str) {
        logger.on_log_message_added(
            Time::UNIX_EPOCH,
            LogSource::HINTS,
            file!(),
            line!() as i32,
            message.as_bytes(),
        );
    }

    #[test]
    fn receives_profile_logs_only_and_isolates_other_profiles() {
        let profile_logger = new_logger();
        let other_profile_logger = new_logger();
        let mut fixture = Fixture::new();

        let _handler = OptimizationGuideInternalsPageHandlerImpl::new(
            fixture.bind_and_get_remote(),
            Some(&profile_logger),
            None,
            None,
        );

        assert!(profile_logger.should_enable_debug_logs());
        assert!(!other_profile_logger.should_enable_debug_logs());

        log_message(&profile_logger, "profile_msg");
        log_message(&other_profile_logger, "other_profile_secret_url");
        fixture.task_queue.run_until_idle();

        assert_eq!(fixture.messages(), vec!["profile_msg"]);
    }

    #[test]
    fn receives_global_logs_when_allowed() {
        let profile_logger = new_logger();
        let global_logger = new_logger();
        let mut fixture = Fixture::new();

        let _handler = OptimizationGuideInternalsPageHandlerImpl::new(
            fixture.bind_and_get_remote(),
            Some(&profile_logger),
            Some(&global_logger),
            Some(Box::new(|| true)),
        );

        assert!(profile_logger.should_enable_debug_logs());
        assert!(global_logger.should_enable_debug_logs());

        log_message(&profile_logger, "profile_msg");
        log_message(&global_logger, "global_msg");
        fixture.task_queue.run_until_idle();

        assert_eq!(fixture.messages(), vec!["profile_msg", "global_msg"]);
    }

    #[test]
    fn does_not_observe_global_logger_when_disallowed_at_construction() {
        let profile_logger = new_logger();
        let global_logger = new_logger();
        let mut fixture = Fixture::new();

        let _handler = OptimizationGuideInternalsPageHandlerImpl::new(
            fixture.bind_and_get_remote(),
            Some(&profile_logger),
            Some(&global_logger),
            Some(Box::new(|| false)),
        );

        assert!(profile_logger.should_enable_debug_logs());
        assert!(!global_logger.should_enable_debug_logs());

        log_message(&profile_logger, "profile_msg");
        log_message(&global_logger, "global_msg");
        fixture.task_queue.run_until_idle();

        assert_eq!(fixture.messages(), vec!["profile_msg"]);
    }

    #[test]
    fn stops_forwarding_global_logs_when_disallowed_later() {
        let profile_logger = new_logger();
        let global_logger = new_logger();
        let mut fixture = Fixture::new();
        let allow_global_logs = Rc::new(Cell::new(true));
        let allow_for_handler = allow_global_logs.clone();

        let _handler = OptimizationGuideInternalsPageHandlerImpl::new(
            fixture.bind_and_get_remote(),
            Some(&profile_logger),
            Some(&global_logger),
            Some(Box::new(move || allow_for_handler.get())),
        );

        log_message(&global_logger, "global_before");
        assert!(global_logger.should_enable_debug_logs());
        allow_global_logs.set(false);
        log_message(&global_logger, "global_after_blocked");
        assert!(!global_logger.should_enable_debug_logs());
        log_message(&profile_logger, "profile_after");
        fixture.task_queue.run_until_idle();

        assert_eq!(fixture.messages(), vec!["global_before", "profile_after"]);
    }

    #[test]
    fn fails_closed_on_default_allow_global_logs_callback() {
        let profile_logger = new_logger();
        let global_logger = new_logger();
        let mut fixture = Fixture::new();

        let _handler = OptimizationGuideInternalsPageHandlerImpl::new(
            fixture.bind_and_get_remote(),
            Some(&profile_logger),
            Some(&global_logger),
            None,
        );

        assert!(profile_logger.should_enable_debug_logs());
        assert!(!global_logger.should_enable_debug_logs());

        log_message(&profile_logger, "profile_msg");
        log_message(&global_logger, "global_msg");
        fixture.task_queue.run_until_idle();

        assert_eq!(fixture.messages(), vec!["profile_msg"]);
    }
}
