// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_display_egl_util.h` and `.cc`: the utility that adds platform
//! attributes to an EGL display, and one process-wide instance of it.
//!
//! The C++ class is pure virtual apart from the destructor, so it is a trait.
//! The process-wide instance is a `static` behind a `Mutex`. `get_instance`
//! gives the stub when no instance has been set.
//!
//! The methods take `&self`, because the instance is shared as an `Arc`.
//! An implementation that keeps state uses interior mutability.
//!
//! The EGL types are the C types of `third_party/angle/include/EGL/egl.h`,
//! which is not in the source tree. They are defined here as in
//! `ui-ozone-s1`'s `platform_gl_egl_utility`.
//!
//! `base::ScopedEnvironmentVariableOverride` is returned as a boxed value
//! that is dropped to undo the override, since no crate has that class.

use std::sync::{Arc, Mutex};

/// `EGLenum` (C `unsigned int`).
pub type EGLenum = u32;

/// `EGLint` (C `int32_t`).
pub type EGLint = i32;

/// `EGLAttrib` (C `intptr_t`).
pub type EGLAttrib = isize;

/// `gl::GLDisplayEglUtil`.
pub trait GLDisplayEglUtil: Send + Sync {
    /// `GetPlatformExtraDisplayAttribs(platform_type, attributes)`: appends the
    /// display attributes of `platform_type`.
    fn get_platform_extra_display_attribs(
        &self,
        platform_type: EGLenum,
        attributes: &mut Vec<EGLAttrib>,
    );

    /// `ChoosePlatformCustomAlphaAndBufferSize(alpha_size, buffer_size)`: sets
    /// a custom alpha and buffer size for the platform.
    fn choose_platform_custom_alpha_and_buffer_size(
        &self,
        alpha_size: &mut EGLint,
        buffer_size: &mut EGLint,
    );

    /// `MaybeGetScopedDisplayUnsetForVulkan()`: X11 specific. Returns the
    /// scoped unset of the display variable, when a Vulkan surface is not
    /// supported. Dropping the box restores the variable.
    fn maybe_get_scoped_display_unset_for_vulkan(&self) -> Option<Box<dyn Send>>;
}

/// `GLDisplayEglUtilStub`: the default instance, which changes nothing.
#[derive(Debug)]
struct GLDisplayEglUtilStub;

impl GLDisplayEglUtil for GLDisplayEglUtilStub {
    fn get_platform_extra_display_attribs(
        &self,
        _platform_type: EGLenum,
        _attributes: &mut Vec<EGLAttrib>,
    ) {
    }

    fn choose_platform_custom_alpha_and_buffer_size(
        &self,
        _alpha_size: &mut EGLint,
        _buffer_size: &mut EGLint,
    ) {
    }

    fn maybe_get_scoped_display_unset_for_vulkan(&self) -> Option<Box<dyn Send>> {
        None
    }
}

/// The process-wide instance, `g_instance` in C++. `None` until one is set.
static INSTANCE: Mutex<Option<Arc<dyn GLDisplayEglUtil>>> = Mutex::new(None);

/// `GLDisplayEglUtil::GetInstance()`: the set instance, or the stub when none
/// is set. The stub is then set as the instance.
pub fn get_instance() -> Arc<dyn GLDisplayEglUtil> {
    let mut instance = lock_instance();
    if let Some(current) = instance.as_ref() {
        return Arc::clone(current);
    }
    let stub: Arc<dyn GLDisplayEglUtil> = Arc::new(GLDisplayEglUtilStub);
    *instance = Some(Arc::clone(&stub));
    stub
}

/// `GLDisplayEglUtil::SetInstance(gl_display_util)`. `None` clears the
/// instance, as a null pointer does in C++.
pub fn set_instance(gl_display_util: Option<Arc<dyn GLDisplayEglUtil>>) {
    *lock_instance() = gl_display_util;
}

fn lock_instance() -> std::sync::MutexGuard<'static, Option<Arc<dyn GLDisplayEglUtil>>> {
    // A poisoned lock still holds a whole value, so it is used as it is.
    INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records each call, so that the test can see that it was made.
    struct FakeUtil {
        calls: Mutex<Vec<&'static str>>,
    }

    impl GLDisplayEglUtil for FakeUtil {
        fn get_platform_extra_display_attribs(
            &self,
            platform_type: EGLenum,
            attributes: &mut Vec<EGLAttrib>,
        ) {
            self.calls.lock().unwrap().push("attribs");
            attributes.push(EGLAttrib::try_from(platform_type).unwrap_or(0));
        }

        fn choose_platform_custom_alpha_and_buffer_size(
            &self,
            alpha_size: &mut EGLint,
            buffer_size: &mut EGLint,
        ) {
            self.calls.lock().unwrap().push("sizes");
            *alpha_size = 8;
            *buffer_size = 32;
        }

        fn maybe_get_scoped_display_unset_for_vulkan(&self) -> Option<Box<dyn Send>> {
            self.calls.lock().unwrap().push("vulkan");
            Some(Box::new(7u8))
        }
    }

    #[test]
    fn stub_changes_nothing_and_has_no_vulkan_override() {
        let stub = GLDisplayEglUtilStub;
        let mut attributes = vec![1];
        stub.get_platform_extra_display_attribs(0x3000, &mut attributes);
        assert_eq!(attributes, vec![1]);

        let mut alpha = 5;
        let mut buffer = 6;
        stub.choose_platform_custom_alpha_and_buffer_size(&mut alpha, &mut buffer);
        assert_eq!((alpha, buffer), (5, 6));

        assert!(stub.maybe_get_scoped_display_unset_for_vulkan().is_none());
    }

    #[test]
    fn set_instance_is_returned_by_get_instance_and_none_restores_the_stub() {
        let fake = Arc::new(FakeUtil {
            calls: Mutex::new(Vec::new()),
        });
        let fake_dyn: Arc<dyn GLDisplayEglUtil> = fake.clone();
        set_instance(Some(fake_dyn));

        let instance = get_instance();
        let mut attributes = Vec::new();
        instance.get_platform_extra_display_attribs(3, &mut attributes);
        let mut alpha = 0;
        let mut buffer = 0;
        instance.choose_platform_custom_alpha_and_buffer_size(&mut alpha, &mut buffer);
        let guard = instance.maybe_get_scoped_display_unset_for_vulkan();
        assert!(guard.is_some());
        drop(guard);

        assert_eq!(attributes, vec![3]);
        assert_eq!((alpha, buffer), (8, 32));
        assert_eq!(
            *fake.calls.lock().unwrap(),
            vec!["attribs", "sizes", "vulkan"]
        );

        set_instance(None);
        let stub = get_instance();
        assert!(stub.maybe_get_scoped_display_unset_for_vulkan().is_none());
    }
}
