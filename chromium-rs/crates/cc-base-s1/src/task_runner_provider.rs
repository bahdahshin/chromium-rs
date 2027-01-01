// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/trees/task_runner_provider.h`: the main-thread and impl-thread task
//! runners of a layer tree, and the checks of which thread is running.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, ThreadId};

/// The part of `base::SingleThreadTaskRunner` that this file uses.
///
/// The runners are shared between threads, so they are `Send + Sync`.
pub trait SingleThreadTaskRunner: Send + Sync {
    /// `BelongsToCurrentThread()`.
    fn belongs_to_current_thread(&self) -> bool;
}

/// `cc::TaskRunnerProvider`.
pub struct TaskRunnerProvider {
    main_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
    impl_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
    /// The thread that created the provider. The main thread is the one that
    /// created the layer tree.
    main_thread_id: ThreadId,
    /// Set by `set_current_thread_is_impl_thread`.
    impl_thread_is_overridden: AtomicBool,
    /// Set by `DebugScopedSetMainThreadBlocked`.
    is_main_thread_blocked: AtomicBool,
    /// For GPU-side display trees the main thread is also the impl thread, so
    /// the layer tree has no Proxy or Scheduler. The main and impl checks then
    /// always pass.
    for_display_tree: bool,
}

impl TaskRunnerProvider {
    /// `TaskRunnerProvider(main, impl)`, the protected constructor. The
    /// debug-only state is set up in every build; only the checks depend on
    /// `cfg!(debug_assertions)`, which plays the role of `DCHECK_IS_ON()`.
    pub fn new(
        main_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
        impl_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
    ) -> Self {
        Self {
            main_task_runner,
            impl_task_runner,
            main_thread_id: thread::current().id(),
            impl_thread_is_overridden: AtomicBool::new(false),
            is_main_thread_blocked: AtomicBool::new(false),
            for_display_tree: false,
        }
    }

    /// `Create`. Returns a box, as the C++ returns a `unique_ptr`.
    pub fn create(
        main_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
        impl_task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
    ) -> Box<Self> {
        Box::new(Self::new(main_task_runner, impl_task_runner))
    }

    /// `CreateForDisplayTree`: one runner serves as the main and the impl task
    /// runner.
    pub fn create_for_display_tree(
        task_runner: Option<Arc<dyn SingleThreadTaskRunner>>,
    ) -> Box<Self> {
        let mut provider = Self::new(task_runner.clone(), task_runner);
        provider.for_display_tree = true;
        Box::new(provider)
    }

    /// `MainThreadTaskRunner()`.
    pub fn main_thread_task_runner(&self) -> Option<&Arc<dyn SingleThreadTaskRunner>> {
        self.main_task_runner.as_ref()
    }

    /// `HasImplThread()`.
    pub fn has_impl_thread(&self) -> bool {
        self.for_display_tree || self.impl_task_runner.is_some()
    }

    /// `ImplThreadTaskRunner()`. For a display tree this is the main runner.
    pub fn impl_thread_task_runner(&self) -> Option<&Arc<dyn SingleThreadTaskRunner>> {
        if self.for_display_tree {
            self.main_task_runner.as_ref()
        } else {
            self.impl_task_runner.as_ref()
        }
    }

    /// `IsMainThread()`.
    pub fn is_main_thread(&self) -> bool {
        if self.for_display_tree {
            return true;
        }
        if !cfg!(debug_assertions) {
            return true;
        }
        if self.impl_thread_is_overridden.load(Ordering::SeqCst) {
            return false;
        }
        let is_main_thread = thread::current().id() == self.main_thread_id;
        if is_main_thread {
            if let Some(runner) = &self.main_task_runner {
                debug_assert!(runner.belongs_to_current_thread());
            }
        }
        is_main_thread
    }

    /// `IsImplThread()`.
    pub fn is_impl_thread(&self) -> bool {
        if self.for_display_tree {
            return true;
        }
        if !cfg!(debug_assertions) {
            return true;
        }
        if self.impl_thread_is_overridden.load(Ordering::SeqCst) {
            return true;
        }
        match &self.impl_task_runner {
            None => false,
            Some(runner) => runner.belongs_to_current_thread(),
        }
    }

    /// `SetCurrentThreadIsImplThread`. Only has an effect in debug builds.
    pub fn set_current_thread_is_impl_thread(&self, is_impl_thread: bool) {
        self.impl_thread_is_overridden
            .store(is_impl_thread, Ordering::SeqCst);
    }

    /// `IsMainThreadBlocked()`. Always true for a display tree, and in release
    /// builds, as in the C++.
    pub fn is_main_thread_blocked(&self) -> bool {
        if self.for_display_tree {
            return true;
        }
        if !cfg!(debug_assertions) {
            return true;
        }
        self.is_main_thread_blocked.load(Ordering::SeqCst)
    }

    /// `SetMainThreadBlocked`. Only has an effect in debug builds.
    pub fn set_main_thread_blocked(&self, is_main_thread_blocked: bool) {
        self.is_main_thread_blocked
            .store(is_main_thread_blocked, Ordering::SeqCst);
    }
}

impl Drop for TaskRunnerProvider {
    fn drop(&mut self) {
        debug_assert!(self.is_main_thread());
    }
}

/// `DebugScopedSetMainThreadBlocked`: marks the main thread as blocked while in
/// scope. In release builds it does nothing.
pub struct DebugScopedSetMainThreadBlocked<'a> {
    task_runner_provider: &'a TaskRunnerProvider,
}

impl<'a> DebugScopedSetMainThreadBlocked<'a> {
    /// Marks the main thread as blocked.
    pub fn new(task_runner_provider: &'a TaskRunnerProvider) -> Self {
        if cfg!(debug_assertions) {
            debug_assert!(!task_runner_provider.is_main_thread_blocked());
            task_runner_provider.set_main_thread_blocked(true);
        }
        Self {
            task_runner_provider,
        }
    }
}

impl Drop for DebugScopedSetMainThreadBlocked<'_> {
    fn drop(&mut self) {
        if cfg!(debug_assertions) {
            debug_assert!(self.task_runner_provider.is_main_thread_blocked());
            self.task_runner_provider.set_main_thread_blocked(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runner that belongs to the thread that created it.
    struct ThreadRunner {
        owner: ThreadId,
    }

    impl ThreadRunner {
        fn for_current_thread() -> Arc<dyn SingleThreadTaskRunner> {
            Arc::new(Self {
                owner: thread::current().id(),
            })
        }
    }

    impl SingleThreadTaskRunner for ThreadRunner {
        fn belongs_to_current_thread(&self) -> bool {
            thread::current().id() == self.owner
        }
    }

    #[test]
    fn main_and_impl_runners_are_returned() {
        let main = ThreadRunner::for_current_thread();
        let impl_runner = ThreadRunner::for_current_thread();
        let provider = TaskRunnerProvider::create(Some(main.clone()), Some(impl_runner.clone()));
        assert!(Arc::ptr_eq(
            &main,
            provider.main_thread_task_runner().unwrap_or(&main)
        ));
        assert!(Arc::ptr_eq(
            &impl_runner,
            provider.impl_thread_task_runner().unwrap_or(&impl_runner)
        ));
        assert!(provider.has_impl_thread());
    }

    #[test]
    fn no_impl_runner_means_no_impl_thread() {
        let provider = TaskRunnerProvider::create(Some(ThreadRunner::for_current_thread()), None);
        assert!(!provider.has_impl_thread());
        assert!(provider.impl_thread_task_runner().is_none());
        assert!(!provider.is_impl_thread());
    }

    #[test]
    fn display_tree_uses_the_main_runner_as_impl_runner() {
        let runner = ThreadRunner::for_current_thread();
        let provider = TaskRunnerProvider::create_for_display_tree(Some(runner.clone()));
        assert!(provider.has_impl_thread());
        assert!(Arc::ptr_eq(
            &runner,
            provider.impl_thread_task_runner().unwrap_or(&runner)
        ));
        assert!(provider.is_main_thread());
        assert!(provider.is_impl_thread());
        assert!(provider.is_main_thread_blocked());
    }

    #[test]
    fn main_thread_is_checked_against_the_creating_thread() {
        let provider = TaskRunnerProvider::create(Some(ThreadRunner::for_current_thread()), None);
        assert!(provider.is_main_thread());
        assert!(!provider.is_impl_thread());
        let provider_ref = &provider;
        let on_other_thread = thread::scope(|scope| {
            scope
                .spawn(move || (provider_ref.is_main_thread(), provider_ref.is_impl_thread()))
                .join()
                .unwrap_or((true, true))
        });
        assert_eq!((false, false), on_other_thread);
    }

    #[test]
    fn impl_thread_override_is_visible_on_any_thread() {
        let provider = TaskRunnerProvider::create(
            Some(ThreadRunner::for_current_thread()),
            Some(ThreadRunner::for_current_thread()),
        );
        provider.set_current_thread_is_impl_thread(true);
        assert!(!provider.is_main_thread());
        assert!(provider.is_impl_thread());
        provider.set_current_thread_is_impl_thread(false);
        assert!(provider.is_main_thread());
    }

    #[test]
    fn scoped_main_thread_blocked_sets_and_clears_the_flag() {
        let provider = TaskRunnerProvider::create(None, None);
        assert!(!provider.is_main_thread_blocked());
        {
            let _blocked = DebugScopedSetMainThreadBlocked::new(&provider);
            assert!(provider.is_main_thread_blocked());
        }
        assert!(!provider.is_main_thread_blocked());
    }
}
