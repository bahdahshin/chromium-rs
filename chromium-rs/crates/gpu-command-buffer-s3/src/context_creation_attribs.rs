// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/context_creation_attribs.h` and `.cc`.

/// `gpu::ContextType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextType {
    Webgl1,
    Webgl2,
    Opengles2,
    Opengles3,
}

impl ContextType {
    /// `CONTEXT_TYPE_LAST`: the last value of the enum, which is `Opengles3`.
    pub const LAST: ContextType = ContextType::Opengles3;
}

/// `IsWebGLContextType()`: true for WebGL 1 and WebGL 2.
pub fn is_webgl_context_type(context_type: ContextType) -> bool {
    match context_type {
        ContextType::Webgl1 | ContextType::Webgl2 => true,
        ContextType::Opengles2 | ContextType::Opengles3 => false,
    }
}

/// `IsWebGL1OrES2ContextType()`.
pub fn is_webgl1_or_es2_context_type(context_type: ContextType) -> bool {
    match context_type {
        ContextType::Webgl1 | ContextType::Opengles2 => true,
        ContextType::Webgl2 | ContextType::Opengles3 => false,
    }
}

/// `IsWebGL2OrES3ContextType()`.
pub fn is_webgl2_or_es3_context_type(context_type: ContextType) -> bool {
    match context_type {
        ContextType::Opengles3 | ContextType::Webgl2 => true,
        ContextType::Webgl1 | ContextType::Opengles2 => false,
    }
}

/// `IsWebGL2OrES3OrHigherContextType()`. It is the same as
/// [`is_webgl2_or_es3_context_type`] in the C++ code.
pub fn is_webgl2_or_es3_or_higher_context_type(context_type: ContextType) -> bool {
    match context_type {
        ContextType::Opengles3 | ContextType::Webgl2 => true,
        ContextType::Webgl1 | ContextType::Opengles2 => false,
    }
}

/// `ContextTypeToLabel()`.
pub fn context_type_to_label(context_type: ContextType) -> &'static str {
    match context_type {
        ContextType::Opengles2 => "OPENGLES2",
        ContextType::Opengles3 => "OPENGLES3",
        ContextType::Webgl1 => "WEBGL1",
        ContextType::Webgl2 => "WEBGL2",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webgl_and_es_predicates() {
        assert!(is_webgl_context_type(ContextType::Webgl1));
        assert!(is_webgl_context_type(ContextType::Webgl2));
        assert!(!is_webgl_context_type(ContextType::Opengles3));
        assert!(is_webgl1_or_es2_context_type(ContextType::Opengles2));
        assert!(!is_webgl1_or_es2_context_type(ContextType::Webgl2));
        assert!(is_webgl2_or_es3_context_type(ContextType::Opengles3));
        assert!(!is_webgl2_or_es3_context_type(ContextType::Webgl1));
        assert!(is_webgl2_or_es3_or_higher_context_type(ContextType::Webgl2));
        assert!(!is_webgl2_or_es3_or_higher_context_type(
            ContextType::Opengles2
        ));
    }

    #[test]
    fn labels() {
        assert_eq!(context_type_to_label(ContextType::Opengles2), "OPENGLES2");
        assert_eq!(context_type_to_label(ContextType::Opengles3), "OPENGLES3");
        assert_eq!(context_type_to_label(ContextType::Webgl1), "WEBGL1");
        assert_eq!(context_type_to_label(ContextType::Webgl2), "WEBGL2");
    }
}
