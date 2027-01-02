// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/mojom/gl_implementation_mojom_traits.h` and `.cc`: converts the GL
//! implementation enums and `GLImplementationParts` to and from their mojom
//! types.
//!
//! The C++ `EnumTraits` and `StructTraits` become functions. A mojom value
//! that is not one of the enum's values cannot be read: the C++ `ReadGl` and
//! `ReadAngle` fail, and so does [`read_gl_implementation_parts`], which
//! returns `None`.

use chromium_mojom::ui::gl::mojom::gl_implementation::{
    ANGLEImplementation as MojomAngleImplementation, GLImplementation as MojomGlImplementation,
};
use ui_gl_s1::angle_implementation::ANGLEImplementation;
use ui_gl_s2::gl_implementation::{GlImplementation, GlImplementationParts};

/// `EnumTraits<gl::mojom::GLImplementation, gl::GLImplementation>::ToMojom`.
pub fn gl_implementation_to_mojom(impl_: GlImplementation) -> MojomGlImplementation {
    match impl_ {
        GlImplementation::None => MojomGlImplementation::kGLImplementationNone,
        GlImplementation::EglGles2 => MojomGlImplementation::kGLImplementationEGLGLES2,
        GlImplementation::MockGl => MojomGlImplementation::kGLImplementationMockGL,
        GlImplementation::StubGl => MojomGlImplementation::kGLImplementationStubGL,
        GlImplementation::Disabled => MojomGlImplementation::kGLImplementationDisabled,
        GlImplementation::EglAngle => MojomGlImplementation::kGLImplementationEGLANGLE,
    }
}

/// `EnumTraits<gl::mojom::GLImplementation, gl::GLImplementation>::FromMojom`.
pub fn gl_implementation_from_mojom(input: MojomGlImplementation) -> GlImplementation {
    match input {
        MojomGlImplementation::kGLImplementationNone => GlImplementation::None,
        MojomGlImplementation::kGLImplementationEGLGLES2 => GlImplementation::EglGles2,
        MojomGlImplementation::kGLImplementationMockGL => GlImplementation::MockGl,
        MojomGlImplementation::kGLImplementationStubGL => GlImplementation::StubGl,
        MojomGlImplementation::kGLImplementationDisabled => GlImplementation::Disabled,
        MojomGlImplementation::kGLImplementationEGLANGLE => GlImplementation::EglAngle,
    }
}

/// `EnumTraits<gl::mojom::ANGLEImplementation, gl::ANGLEImplementation>::ToMojom`.
pub fn angle_implementation_to_mojom(impl_: ANGLEImplementation) -> MojomAngleImplementation {
    match impl_ {
        ANGLEImplementation::None => MojomAngleImplementation::kNone,
        ANGLEImplementation::D3D11 => MojomAngleImplementation::kD3D11,
        ANGLEImplementation::OpenGL => MojomAngleImplementation::kOpenGL,
        ANGLEImplementation::OpenGLES => MojomAngleImplementation::kOpenGLES,
        ANGLEImplementation::Null => MojomAngleImplementation::kNull,
        ANGLEImplementation::Vulkan => MojomAngleImplementation::kVulkan,
        ANGLEImplementation::SwiftShader => MojomAngleImplementation::kSwiftShader,
        ANGLEImplementation::Metal => MojomAngleImplementation::kMetal,
        ANGLEImplementation::D3D11Warp => MojomAngleImplementation::kD3D11Warp,
        ANGLEImplementation::Default => MojomAngleImplementation::kDefault,
    }
}

/// `EnumTraits<gl::mojom::ANGLEImplementation, gl::ANGLEImplementation>::FromMojom`.
pub fn angle_implementation_from_mojom(input: MojomAngleImplementation) -> ANGLEImplementation {
    match input {
        MojomAngleImplementation::kNone => ANGLEImplementation::None,
        MojomAngleImplementation::kD3D11 => ANGLEImplementation::D3D11,
        MojomAngleImplementation::kOpenGL => ANGLEImplementation::OpenGL,
        MojomAngleImplementation::kOpenGLES => ANGLEImplementation::OpenGLES,
        MojomAngleImplementation::kNull => ANGLEImplementation::Null,
        MojomAngleImplementation::kVulkan => ANGLEImplementation::Vulkan,
        MojomAngleImplementation::kSwiftShader => ANGLEImplementation::SwiftShader,
        MojomAngleImplementation::kMetal => ANGLEImplementation::Metal,
        MojomAngleImplementation::kD3D11Warp => ANGLEImplementation::D3D11Warp,
        MojomAngleImplementation::kDefault => ANGLEImplementation::Default,
    }
}

/// `StructTraits<GLImplementationPartsDataView, GLImplementationParts>::gl`.
pub fn gl_implementation_parts_gl(input: &GlImplementationParts) -> GlImplementation {
    input.gl
}

/// `StructTraits<GLImplementationPartsDataView, GLImplementationParts>::angle`.
pub fn gl_implementation_parts_angle(input: &GlImplementationParts) -> ANGLEImplementation {
    input.angle
}

/// `StructTraits<GLImplementationPartsDataView, GLImplementationParts>::Read`.
///
/// `gl` and `angle` are the wire values of the two fields. Returns `None` when
/// either one is not a value of its mojom enum, as `ReadGl` and `ReadAngle`
/// fail then. Each C++ read goes on only when the one before it succeeded.
pub fn read_gl_implementation_parts(gl: i32, angle: i32) -> Option<GlImplementationParts> {
    let gl = MojomGlImplementation::from_i32(gl)?;
    let angle = MojomAngleImplementation::from_i32(angle)?;
    Some(GlImplementationParts {
        gl: gl_implementation_from_mojom(gl),
        angle: angle_implementation_from_mojom(angle),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_GL: [GlImplementation; 6] = [
        GlImplementation::None,
        GlImplementation::EglGles2,
        GlImplementation::MockGl,
        GlImplementation::StubGl,
        GlImplementation::Disabled,
        GlImplementation::EglAngle,
    ];

    const ALL_ANGLE: [ANGLEImplementation; 10] = [
        ANGLEImplementation::None,
        ANGLEImplementation::D3D11,
        ANGLEImplementation::OpenGL,
        ANGLEImplementation::OpenGLES,
        ANGLEImplementation::Null,
        ANGLEImplementation::Vulkan,
        ANGLEImplementation::SwiftShader,
        ANGLEImplementation::Metal,
        ANGLEImplementation::D3D11Warp,
        ANGLEImplementation::Default,
    ];

    #[test]
    fn gl_enum_round_trips() {
        for value in ALL_GL {
            assert_eq!(
                value,
                gl_implementation_from_mojom(gl_implementation_to_mojom(value))
            );
        }
        assert_eq!(
            MojomGlImplementation::kGLImplementationEGLANGLE,
            gl_implementation_to_mojom(GlImplementation::EglAngle)
        );
    }

    #[test]
    fn angle_enum_round_trips_by_name_not_by_number() {
        for value in ALL_ANGLE {
            assert_eq!(
                value,
                angle_implementation_from_mojom(angle_implementation_to_mojom(value))
            );
        }
        // The wire numbers of D3D11Warp and Default are 8 and 9, while the
        // local enum has them the other way round.
        assert_eq!(
            MojomAngleImplementation::kD3D11Warp,
            angle_implementation_to_mojom(ANGLEImplementation::D3D11Warp)
        );
        assert_eq!(
            Some(MojomAngleImplementation::kD3D11Warp),
            MojomAngleImplementation::from_i32(8)
        );
    }

    #[test]
    fn parts_are_read_and_invalid_values_fail() {
        let parts = read_gl_implementation_parts(5, 2).expect("valid values");
        assert_eq!(
            GlImplementation::EglAngle,
            gl_implementation_parts_gl(&parts)
        );
        assert_eq!(
            ANGLEImplementation::OpenGL,
            gl_implementation_parts_angle(&parts)
        );

        assert!(read_gl_implementation_parts(6, 2).is_none());
        assert!(read_gl_implementation_parts(0, 10).is_none());
        assert!(read_gl_implementation_parts(-1, 0).is_none());
    }
}
