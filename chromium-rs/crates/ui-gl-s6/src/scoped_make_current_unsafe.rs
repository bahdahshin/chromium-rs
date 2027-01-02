// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/scoped_make_current_unsafe.h` and `.cc`.
//!
//! Makes a context and a surface current for a scope, and makes the previous
//! ones current again when the scope ends. The C++ holds raw pointers; here
//! the scope holds `Rc` clones, so the objects live at least as long as the
//! scope.

use std::rc::Rc;

use ui_gl_s1::gl_context::{get_current_surface, GlContext, GlSurface};

/// `ui::ScopedMakeCurrentUnsafe`.
pub struct ScopedMakeCurrentUnsafe {
    previous_context: Option<Rc<GlContext>>,
    previous_surface: Option<Rc<dyn GlSurface>>,
    context: Rc<GlContext>,
    surface: Rc<dyn GlSurface>,
    is_context_current: bool,
}

impl ScopedMakeCurrentUnsafe {
    /// Records the current context and surface, then makes `context` current
    /// with `surface`. `IsContextCurrent()` tells whether that worked.
    pub fn new(context: Rc<GlContext>, surface: Rc<dyn GlSurface>) -> Self {
        let previous_context = GlContext::get_current();
        let previous_surface = get_current_surface();
        let is_context_current = context.make_current(&surface);
        Self {
            previous_context,
            previous_surface,
            context,
            surface,
            is_context_current,
        }
    }

    /// Returns whether the context is current.
    pub fn is_context_current(&self) -> bool {
        self.is_context_current
    }
}

impl Drop for ScopedMakeCurrentUnsafe {
    /// Makes the previous context and surface current again. With no previous
    /// context, releases the context and the surface.
    fn drop(&mut self) {
        match &self.previous_context {
            Some(previous_context) => match &self.previous_surface {
                Some(previous_surface) => {
                    previous_context.make_current(previous_surface);
                }
                None => {
                    // The C++ has a DCHECK here that a previous surface exists,
                    // and then makes the context current with a null surface.
                    // Here the default surface of the previous context is used.
                    previous_context.make_current_default();
                }
            },
            None => self.context.release_current(Some(&self.surface)),
        }
    }
}
