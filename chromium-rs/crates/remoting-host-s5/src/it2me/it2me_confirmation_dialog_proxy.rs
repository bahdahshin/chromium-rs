// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/it2me/it2me_confirmation_dialog_proxy.{h,cc}`.
//!
//! The proxy calls a dialog that must run on the UI thread from the caller's
//! thread. Each side has its own task queue: `ui_task_runner` runs the dialog,
//! and `caller_task_runner` runs the callback. The C++ `Core` lives on the UI
//! thread, and is deleted there; here it is shared with `Rc`, and the posted
//! tasks hold it weakly, as the C++ `WeakPtr`s do.
//!
//! Differences from the C++:
//! - The caller's task queue is passed to [`It2MeConfirmationDialogProxy::new`],
//!   since Rust has no "current thread" to look up.
//! - The DCHECKs that check the thread are left out: each task queue runs on
//!   the thread that owns it.
//! - The dialog's callback is not weakly bound to `Core`. It only posts to the
//!   caller's task queue, and that task checks the proxy as the C++ does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_host_s2::it2me::it2me_confirmation_dialog::{
    It2MeConfirmationDialog, Result as DialogResult, ResultCallback,
};

/// The callback of the caller, which lives on the caller's thread. The `Core`
/// posts the result to it through a weak pointer.
struct ProxyState {
    callback: RefCell<Option<ResultCallback>>,
}

impl ProxyState {
    /// `It2MeConfirmationDialogProxy::ReportResult()`.
    fn report_result(&self, result: DialogResult) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

/// `It2MeConfirmationDialogProxy::Core`. It runs on the UI thread.
struct Core {
    ui_task_runner: TaskQueue,
    caller_task_runner: TaskQueue,
    parent: Weak<ProxyState>,
    dialog: Box<dyn It2MeConfirmationDialog>,
    is_disabled_by_caller: bool,
    is_disabled_for_drain: bool,
}

impl Core {
    /// `Core::Core()`.
    fn new(
        ui_task_runner: TaskQueue,
        caller_task_runner: TaskQueue,
        parent: Weak<ProxyState>,
        dialog: Box<dyn It2MeConfirmationDialog>,
    ) -> Self {
        Self {
            ui_task_runner,
            caller_task_runner,
            parent,
            dialog,
            is_disabled_by_caller: false,
            is_disabled_for_drain: false,
        }
    }

    /// `Core::ReportResult()`: reports the result on the caller's thread. Runs
    /// on the UI thread, and posts to the caller's queue.
    fn report_result(
        caller_task_runner: &TaskQueue,
        parent: &Weak<ProxyState>,
        result: DialogResult,
    ) {
        let parent = parent.clone();
        caller_task_runner.post(move || {
            if let Some(parent) = parent.upgrade() {
                parent.report_result(result);
            }
        });
    }

    /// `Core::Show()`. Must run on the UI thread.
    fn show(core: &Rc<RefCell<Core>>, remote_user_email: String) {
        let ui_task_runner = {
            let mut this = core.borrow_mut();
            // Disables the inputs before showing the dialog, to avoid accidental
            // clicks.
            this.is_disabled_for_drain = true;
            this.update_dialog_inputs();
            this.ui_task_runner.clone()
        };
        // Posts the task that shows the dialog, so that the events that are
        // already queued are handled first.
        let weak = Rc::downgrade(core);
        ui_task_runner.post(move || {
            if let Some(core) = weak.upgrade() {
                Core::show_after_drain(&core, &remote_user_email);
            }
        });
    }

    /// `Core::ShowAfterDrain()`. Must run on the UI thread.
    fn show_after_drain(core: &Rc<RefCell<Core>>, remote_user_email: &str) {
        let mut this = core.borrow_mut();
        let caller_task_runner = this.caller_task_runner.clone();
        let parent = this.parent.clone();
        this.dialog.show(
            remote_user_email,
            Box::new(move |result| Core::report_result(&caller_task_runner, &parent, result)),
        );
        // Enables the inputs again. Some platforms enable them later, with a
        // timer.
        this.is_disabled_for_drain = false;
        this.update_dialog_inputs();
    }

    /// `Core::SetDisableInputs()`. Must run on the UI thread.
    fn set_disable_inputs(core: &Rc<RefCell<Core>>, disable: bool) {
        let mut this = core.borrow_mut();
        this.is_disabled_by_caller = disable;
        this.update_dialog_inputs();
    }

    /// `Core::UpdateDialogInputs()`.
    fn update_dialog_inputs(&mut self) {
        let disable = self.is_disabled_by_caller || self.is_disabled_for_drain;
        self.dialog.set_disable_inputs(disable);
    }
}

/// `It2MeConfirmationDialogProxy`: wraps a dialog that runs on the UI thread,
/// so that it can be used from the caller's thread.
pub struct It2MeConfirmationDialogProxy {
    /// Released to the UI task runner when the proxy is dropped, as the C++
    /// `DeleteSoon()` does.
    core: Option<Rc<RefCell<Core>>>,
    state: Rc<ProxyState>,
    ui_task_runner: TaskQueue,
}

impl It2MeConfirmationDialogProxy {
    /// `ui_task_runner` runs the wrapped `dialog`. `caller_task_runner` is the
    /// queue of the caller, which the result is reported on.
    pub fn new(
        ui_task_runner: TaskQueue,
        caller_task_runner: TaskQueue,
        dialog: Box<dyn It2MeConfirmationDialog>,
    ) -> Self {
        let state = Rc::new(ProxyState {
            callback: RefCell::new(None),
        });
        let core = Rc::new(RefCell::new(Core::new(
            ui_task_runner.clone(),
            caller_task_runner,
            Rc::downgrade(&state),
            dialog,
        )));
        Self {
            core: Some(core),
            state,
            ui_task_runner,
        }
    }

    /// Posts `task` to the UI task runner, which runs it with the core.
    fn post_to_core(&self, task: impl FnOnce(&Rc<RefCell<Core>>) + 'static) {
        if let Some(core) = &self.core {
            let weak = Rc::downgrade(core);
            self.ui_task_runner.post(move || {
                if let Some(core) = weak.upgrade() {
                    task(&core);
                }
            });
        }
    }
}

impl It2MeConfirmationDialog for It2MeConfirmationDialogProxy {
    fn show(&mut self, remote_user_email: &str, callback: ResultCallback) {
        *self.state.callback.borrow_mut() = Some(callback);
        let remote_user_email = remote_user_email.to_string();
        self.post_to_core(move |core| Core::show(core, remote_user_email));
    }

    fn set_disable_inputs(&mut self, disable: bool) {
        self.post_to_core(move |core| Core::set_disable_inputs(core, disable));
    }
}

impl Drop for It2MeConfirmationDialogProxy {
    fn drop(&mut self) {
        // The Core is deleted on the UI thread, after the tasks that are
        // already posted to it.
        if let Some(core) = self.core.take() {
            self.ui_task_runner.post(move || drop(core));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The state of the stub dialog that the test looks at, as `StubIt2MeConfirmationDialog`.
    #[derive(Default)]
    struct StubState {
        inputs_disabled: bool,
        callback: Option<ResultCallback>,
        /// The calls made, in order: `disable`, `enable` and `show`.
        calls: Vec<&'static str>,
        /// What to report from `Show`, if anything.
        report_on_show: Option<DialogResult>,
        /// What to report when inputs are enabled, if anything.
        report_on_enable: Option<DialogResult>,
    }

    struct StubDialog {
        state: Rc<RefCell<StubState>>,
    }

    impl It2MeConfirmationDialog for StubDialog {
        fn show(&mut self, remote_user_email: &str, callback: ResultCallback) {
            assert_eq!(remote_user_email, "faux_remote_user@chromium_test.com");
            let mut state = self.state.borrow_mut();
            assert!(state.callback.is_none());
            // Inputs are disabled by the proxy's draining logic before Show.
            assert!(state.inputs_disabled);
            state.calls.push("show");
            state.callback = Some(callback);
            if let Some(result) = state.report_on_show.take() {
                let callback = state.callback.take();
                drop(state);
                if let Some(callback) = callback {
                    callback(result);
                }
            }
        }

        fn set_disable_inputs(&mut self, disable: bool) {
            let mut state = self.state.borrow_mut();
            state.inputs_disabled = disable;
            state.calls.push(if disable { "disable" } else { "enable" });
            if !disable {
                if let Some(result) = state.report_on_enable.take() {
                    let callback = state.callback.take();
                    drop(state);
                    if let Some(callback) = callback {
                        callback(result);
                    }
                }
            }
        }
    }

    /// Runs both queues until neither has tasks left.
    fn pump(queues: &[&TaskQueue]) {
        loop {
            let before: usize = queues.iter().map(|q| q.pending_count()).sum();
            for queue in queues {
                queue.run_until_idle();
            }
            let after: usize = queues.iter().map(|q| q.pending_count()).sum();
            if after == 0 || after == before {
                break;
            }
        }
    }

    struct Fixture {
        dialog_queue: TaskQueue,
        main_queue: TaskQueue,
        state: Rc<RefCell<StubState>>,
        proxy: It2MeConfirmationDialogProxy,
        results: Rc<RefCell<Vec<DialogResult>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let dialog_queue = TaskQueue::default();
            let main_queue = TaskQueue::default();
            let state = Rc::new(RefCell::new(StubState::default()));
            let dialog = StubDialog {
                state: state.clone(),
            };
            let proxy = It2MeConfirmationDialogProxy::new(
                dialog_queue.clone(),
                main_queue.clone(),
                Box::new(dialog),
            );
            Self {
                dialog_queue,
                main_queue,
                state,
                proxy,
                results: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn result_callback(&self) -> ResultCallback {
            let results = self.results.clone();
            Box::new(move |result| results.borrow_mut().push(result))
        }

        fn pump(&self) {
            pump(&[&self.dialog_queue, &self.main_queue]);
        }
    }

    #[test]
    fn show() {
        let mut f = Fixture::new();
        f.state.borrow_mut().report_on_show = Some(DialogResult::Cancel);
        f.proxy
            .show("faux_remote_user@chromium_test.com", f.result_callback());
        f.pump();
        assert_eq!(*f.results.borrow(), vec![DialogResult::Cancel]);
        assert_eq!(f.state.borrow().calls, vec!["disable", "show", "enable"]);
    }

    #[test]
    fn draining_and_disabling() {
        let mut f = Fixture::new();
        // The expected order on the dialog queue: disable, show, enable. The
        // stub reports OK when the inputs are enabled, after the dialog shows.
        f.state.borrow_mut().report_on_enable = Some(DialogResult::Ok);
        f.proxy
            .show("faux_remote_user@chromium_test.com", f.result_callback());
        f.pump();
        assert_eq!(*f.results.borrow(), vec![DialogResult::Ok]);
        assert_eq!(f.state.borrow().calls, vec!["disable", "show", "enable"]);
    }

    #[test]
    fn event_draining() {
        // The C++ blocks the dialog thread on an event, so that the input task
        // runs after `Show()` has posted `Core::Show`. One queue runs its tasks
        // in order, so a plain task gives the same order here.
        let mut f = Fixture::new();
        let inputs_disabled_seen = Rc::new(Cell::new(false));
        f.state.borrow_mut().report_on_show = Some(DialogResult::Ok);
        // Posts the blocker: a task that does nothing.
        f.dialog_queue.post(|| {});
        f.proxy
            .show("faux_remote_user@chromium_test.com", f.result_callback());
        // The simulated input task: at this point `Core::Show` has run and
        // disabled the inputs.
        let state = f.state.clone();
        let seen = inputs_disabled_seen.clone();
        f.dialog_queue.post(move || {
            seen.set(state.borrow().inputs_disabled);
        });
        f.pump();
        assert!(inputs_disabled_seen.get());
        assert_eq!(*f.results.borrow(), vec![DialogResult::Ok]);
        assert_eq!(f.state.borrow().calls, vec!["disable", "show", "enable"]);
    }
}
