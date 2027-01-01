// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/heap/thread_local.h`.
//!
//! The header has no functions. It chooses the thread-local storage model and
//! whether the getter of a thread-local variable is inlined, from two build
//! flags: `BLINK_HEAP_INSIDE_SHARED_LIBRARY` and the platform. This module keeps
//! the choice for Linux and ChromeOS, which is the platform this port targets.
//! The Windows, Android and Apple choices are not ported.
//!
//! The C++ macros `BLINK_HEAP_DECLARE_THREAD_LOCAL_GETTER` and
//! `BLINK_HEAP_DEFINE_THREAD_LOCAL_GETTER` are the declaration and definition of
//! the getter. In Rust a `thread_local!` item, with its own accessor, is used in
//! their place, so they are not ported.

/// The settings of a thread-local variable for one build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadLocalSettings {
    /// `BLINK_HEAP_THREAD_LOCAL_MODEL`: the TLS model name of the compiler.
    pub model: &'static str,
    /// `BLINK_HEAP_HIDE_THREAD_LOCAL_IN_LIBRARY`: whether the variable is
    /// hidden behind a call.
    pub hide_in_library: bool,
    /// `BLINK_HEAP_INLINE_THREAD_LOCAL_GETTER`: whether the getter is inlined.
    pub inline_getter: bool,
}

/// The settings of the Linux and ChromeOS build. `inside_shared_library` is
/// `BLINK_HEAP_INSIDE_SHARED_LIBRARY`.
///
/// On a component build the variable is hidden behind a call, and the model
/// is `local-dynamic`. On a release build the model is `local-exec`, and the
/// getter is inlined, since the access has no call in it.
pub fn linux_thread_local_settings(inside_shared_library: bool) -> ThreadLocalSettings {
    if inside_shared_library {
        ThreadLocalSettings {
            model: "local-dynamic",
            hide_in_library: true,
            inline_getter: false,
        }
    } else {
        ThreadLocalSettings {
            model: "local-exec",
            hide_in_library: false,
            inline_getter: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_build_hides_the_variable() {
        let settings = linux_thread_local_settings(true);
        assert_eq!(settings.model, "local-dynamic");
        assert!(settings.hide_in_library);
        assert!(!settings.inline_getter);
    }

    #[test]
    fn release_build_inlines_the_getter() {
        let settings = linux_thread_local_settings(false);
        assert_eq!(settings.model, "local-exec");
        assert!(!settings.hide_in_library);
        assert!(settings.inline_getter);
    }
}
