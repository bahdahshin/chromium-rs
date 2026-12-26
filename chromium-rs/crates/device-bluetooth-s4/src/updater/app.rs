// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/updater/app/app.h` and `.cc`: the base class of the updater's
//! applications.
//!
//! The C++ class is a `RefCountedThreadSafe` with virtual methods. Here the
//! state is [`AppState`], and the class is the trait [`App`]. `Run` runs the
//! tasks of a [`TaskQueue`] until `Shutdown` or the end of the queue.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrome_updater_s1::constants::ERROR_OK;
use chrome_updater_s1::updater_scope::UpdaterScope;
use chromium_base::command_line::CommandLine;
use chromium_base::task::{RunLoop, TaskQueue};

use super::get_updater_scope::get_updater_scope;

/// The quit closure of the run loop, which takes the exit code.
pub type QuitCallback = Box<dyn FnOnce(i32)>;

/// The members of the C++ `App`: the updater scope, read once when the app is
/// made, and the quit closure of the run loop.
pub struct AppState {
    updater_scope: UpdaterScope,
    /// `quit_`: set by [`App::run_tasks`], taken by [`App::shutdown`].
    quit: RefCell<Option<QuitCallback>>,
}

impl AppState {
    /// `App()`, which reads `GetUpdaterScope()` for `command_line`.
    pub fn new(command_line: &CommandLine) -> Self {
        Self {
            updater_scope: get_updater_scope(command_line),
            quit: RefCell::new(None),
        }
    }
}

/// Runs the function when it goes out of scope, as `absl::Cleanup` does.
struct Cleanup<F: FnMut()>(F);

impl<F: FnMut()> Drop for Cleanup<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// `updater::App`.
pub trait App {
    /// The state of the app.
    fn state(&self) -> &AppState;

    /// `Initialize()`. Returns an exit code, which is [`ERROR_OK`] when the
    /// app can run.
    fn initialize(&self) -> i32 {
        ERROR_OK
    }

    /// `Uninitialize()`. Runs after the tasks, when `initialize` succeeded.
    fn uninitialize(&self) {}

    /// `FirstTaskRun()`. Runs as the first task of the run loop.
    fn first_task_run(&self);

    /// `updater_scope()`.
    fn updater_scope(&self) -> UpdaterScope {
        self.state().updater_scope
    }

    /// `Run()`: initializes, runs the tasks, and uninitializes. Returns the exit
    /// code.
    fn run(&self, queue: &TaskQueue) -> i32 {
        let exit_code = self.initialize();
        if exit_code != ERROR_OK {
            return exit_code;
        }
        let _uninitialize = Cleanup(|| self.uninitialize());
        self.run_tasks(queue)
    }

    /// `RunTasks()`: runs `first_task_run` and then the loop, until `shutdown`
    /// quits it. Returns the exit code that `shutdown` gave.
    ///
    /// `ScopedDisallowBlocking` is not ported, since `chromium-base` has no
    /// such guard.
    fn run_tasks(&self, queue: &TaskQueue) -> i32 {
        let exit_code = Rc::new(Cell::new(ERROR_OK));
        let run_loop = RunLoop::default();
        let quit = run_loop.quit_closure();
        let exit_code_out = Rc::clone(&exit_code);
        *self.state().quit.borrow_mut() = Some(Box::new(move |code| {
            exit_code_out.set(code);
            quit();
        }));
        self.first_task_run();
        run_loop.run(queue);
        exit_code.get()
    }

    /// `Shutdown(exit_code)`. Does nothing when the loop is not running. The
    /// C++ quit is "when idle"; the port quits at once.
    fn shutdown(&self, exit_code: i32) {
        // The C++ `std::move(quit_)` leaves `quit_` empty, so take it.
        let quit = self.state().quit.borrow_mut().take();
        if let Some(quit) = quit {
            quit(exit_code);
        }
    }
}
