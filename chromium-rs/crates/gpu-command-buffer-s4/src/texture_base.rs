// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/texture_base.h` and `.cc`: the part of a texture
//! that every texture has, which is its service ID and its target.
//!
//! `GetType()` is virtual in the C++, and subclasses override it. Here
//! [`TextureBase::get_type`] is the base implementation, and a subclass
//! overrides it through [`TextureTyped`].

/// `TextureBase::Type`: an identifier for the subclasses, so that a texture can
/// be downcast safely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureType {
    /// `kNone`: the base class.
    None,
    /// `kValidated`.
    Validated,
    /// `kPassthrough`.
    Passthrough,
}

/// `gpu::TextureBase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureBase {
    /// The service side OpenGL ID of the texture.
    service_id: u32,
    /// The target. Zero if not bound yet. Otherwise `GL_TEXTURE_2D`,
    /// `GL_TEXTURE_CUBE_MAP`, `GL_TEXTURE_2D_ARRAY`, `GL_TEXTURE_3D` (for GLES3),
    /// or `GL_TEXTURE_EXTERNAL_OES` for YUV textures.
    target: u32,
}

/// The virtual `GetType()` of [`TextureBase`]. A subclass implements it, and the
/// default is the base class's type.
pub trait TextureTyped {
    /// `GetType()`.
    fn get_type(&self) -> TextureType {
        TextureType::None
    }
}

impl TextureBase {
    /// `TextureBase(service_id)`: the target is not set yet.
    pub fn new(service_id: u32) -> Self {
        Self {
            service_id,
            target: 0,
        }
    }

    /// `service_id()`.
    pub fn service_id(&self) -> u32 {
        self.service_id
    }

    /// `target()`: zero if the texture has not been bound. Once bound to a target
    /// it cannot be bound to another.
    pub fn target(&self) -> u32 {
        self.target
    }

    /// `SetTarget(target)`. The target can only be set once.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when the target is already set, as the C++ DCHECK
    /// does.
    pub fn set_target(&mut self, target: u32) {
        debug_assert_eq!(0, self.target, "you can only set the target once");
        self.target = target;
    }
}

impl TextureTyped for TextureBase {}

#[cfg(test)]
mod tests {
    use super::*;

    const GL_TEXTURE_2D: u32 = 0x0DE1;
    const GL_TEXTURE_CUBE_MAP: u32 = 0x8513;

    #[test]
    fn new_texture_has_no_target() {
        let texture = TextureBase::new(7);
        assert_eq!(texture.service_id(), 7);
        assert_eq!(texture.target(), 0);
        assert_eq!(texture.get_type(), TextureType::None);
    }

    #[test]
    fn target_is_set_once() {
        let mut texture = TextureBase::new(1);
        texture.set_target(GL_TEXTURE_2D);
        assert_eq!(texture.target(), GL_TEXTURE_2D);
    }

    #[test]
    #[should_panic(expected = "only set the target once")]
    fn second_target_panics() {
        let mut texture = TextureBase::new(1);
        texture.set_target(GL_TEXTURE_2D);
        texture.set_target(GL_TEXTURE_CUBE_MAP);
    }
}
