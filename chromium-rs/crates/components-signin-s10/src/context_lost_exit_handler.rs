// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/context_lost_exit_handler.{h,cc}`.
//!
//! The C++ singleton is process-wide, and so is this one: [`get_instance`]
//! returns a `OnceLock` value. The features are passed to
//! [`should_always_exit_on_context_lost`] instead of the global feature list.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use chromium_base::feature::FeatureList;
use gpu_config_s1::gpu_finch_features::ALWAYS_EXIT_ON_CONTEXT_LOST;
use gpu_config_s1::gpu_preferences::{GpuPreferences, GrContextType};

/// `ContextLostExitHandler::ExitCallback`: `base::RepeatingCallback<void(std::string_view)>`.
/// It is shared, as a repeating callback is, so that it can run after the lock
/// is released.
pub type ExitCallback = Arc<dyn Fn(&str) + Send + Sync>;

/// `ShouldAlwaysExitOnContextLost`: true if a context loss should always exit
/// the GPU process for this configuration.
pub fn should_always_exit_on_context_lost(
    gpu_preferences: &GpuPreferences,
    features: &FeatureList,
) -> bool {
    // Exit on context lost by default on all platforms.
    features.is_enabled(&ALWAYS_EXIT_ON_CONTEXT_LOST)
        || gpu_preferences.use_passthrough_cmd_decoder
        || gpu_preferences.gr_context_type != GrContextType::Gl
}

/// `ContextLostExitHandler`: a process-wide singleton that says whether a
/// context loss should terminate the GPU process. All methods are thread safe.
#[derive(Default)]
pub struct ContextLostExitHandler {
    /// `exit_callback_`, guarded by `lock_`.
    exit_callback: Mutex<Option<ExitCallback>>,
}

static INSTANCE: OnceLock<ContextLostExitHandler> = OnceLock::new();

/// `ContextLostExitHandler::GetInstance`.
pub fn get_instance() -> &'static ContextLostExitHandler {
    INSTANCE.get_or_init(ContextLostExitHandler::default)
}

impl ContextLostExitHandler {
    fn lock(&self) -> MutexGuard<'_, Option<ExitCallback>> {
        // A panic in a callback does not stop the other threads from using
        // the handler, as with `base::Lock`.
        self.exit_callback
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `SetExitCallback`: sets the callback that terminates the GPU process on a
    /// context loss. `None` disables the immediate exit.
    ///
    /// # Panics
    ///
    /// Panics if a callback is already set and `callback` is not `None`. The
    /// C++ does this with a `CHECK`.
    pub fn set_exit_callback(&self, callback: Option<ExitCallback>) {
        let mut exit_callback = self.lock();
        // Do not overwrite a callback, except to clear it.
        assert!(
            callback.is_none() || exit_callback.is_none(),
            "an exit callback is already set"
        );
        *exit_callback = callback;
    }

    /// `MaybeExit`: if an exit callback is registered, runs it with `reason`.
    /// The callback runs without the lock held.
    pub fn maybe_exit(&self, reason: &str) {
        let callback = match self.lock().as_ref() {
            Some(callback) => Arc::clone(callback),
            None => return,
        };
        callback(reason);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Clears the callback when it goes out of scope, as the C++
    /// `ScopedClosureRunner` does.
    struct ResetHandler<'a>(&'a ContextLostExitHandler);

    impl Drop for ResetHandler<'_> {
        fn drop(&mut self) {
            self.0.set_exit_callback(None);
        }
    }

    #[test]
    fn maybe_exit_invokes_registered_callback() {
        let handler = get_instance();
        let _reset = ResetHandler(handler);

        // No-op when no callback is registered.
        handler.maybe_exit("ignored");

        let call_count = Arc::new(AtomicUsize::new(0));
        let last_reason = Arc::new(Mutex::new(String::new()));
        let (count, reason) = (Arc::clone(&call_count), Arc::clone(&last_reason));
        handler.set_exit_callback(Some(Arc::new(move |new_reason: &str| {
            count.fetch_add(1, Ordering::SeqCst);
            *reason.lock().unwrap_or_else(PoisonError::into_inner) = new_reason.to_owned();
        })));

        handler.maybe_exit("test context lost");
        assert_eq!(call_count.load(Ordering::SeqCst), 1);
        assert_eq!(
            *last_reason.lock().unwrap_or_else(PoisonError::into_inner),
            "test context lost"
        );

        handler.set_exit_callback(None);
        handler.maybe_exit("ignored again");
        assert_eq!(call_count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn should_always_exit_on_context_lost_depends_on_the_feature_and_the_preferences() {
        let mut prefs = GpuPreferences {
            use_passthrough_cmd_decoder: false,
            gr_context_type: GrContextType::Gl,
            ..GpuPreferences::default()
        };

        let mut features = FeatureList::default();
        assert!(should_always_exit_on_context_lost(&prefs, &features));

        features.set_enabled(&ALWAYS_EXIT_ON_CONTEXT_LOST, false);
        assert!(!should_always_exit_on_context_lost(&prefs, &features));

        prefs.use_passthrough_cmd_decoder = true;
        assert!(should_always_exit_on_context_lost(&prefs, &features));

        prefs.use_passthrough_cmd_decoder = false;
        prefs.gr_context_type = GrContextType::Vulkan;
        assert!(should_always_exit_on_context_lost(&prefs, &features));

        prefs.gr_context_type = GrContextType::GraphiteDawn;
        assert!(should_always_exit_on_context_lost(&prefs, &features));
    }
}
