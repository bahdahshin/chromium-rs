// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `modules/webgl/webgl_extension_name.h`.

/// `WebGLExtensionName`. The discriminants follow the C++ order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebGLExtensionName {
    ANGLEInstancedArraysName,
    EXTBlendMinMaxName,
    EXTClipControlName,
    EXTColorBufferFloatName,
    EXTColorBufferHalfFloatName,
    EXTConservativeDepthName,
    EXTDepthClampName,
    EXTDisjointTimerQueryName,
    EXTDisjointTimerQueryWebGL2Name,
    EXTFloatBlendName,
    EXTFragDepthName,
    EXTPolygonOffsetClampName,
    EXTRenderSnormName,
    EXTShaderTextureLODName,
    EXTsRGBName,
    EXTTextureCompressionBPTCName,
    EXTTextureCompressionRGTCName,
    EXTTextureFilterAnisotropicName,
    EXTTextureMirrorClampToEdgeName,
    EXTTextureNorm16Name,
    KHRParallelShaderCompileName,
    NVShaderNoperspectiveInterpolationName,
    OESDrawBuffersIndexedName,
    OESElementIndexUintName,
    OESFboRenderMipmapName,
    OESSampleVariablesName,
    OESShaderMultisampleInterpolationName,
    OESStandardDerivativesName,
    OESTextureFloatLinearName,
    OESTextureFloatName,
    OESTextureHalfFloatLinearName,
    OESTextureHalfFloatName,
    OESVertexArrayObjectName,
    OVRMultiview2Name,
    WebGLBlendFuncExtendedName,
    WebGLClipCullDistanceName,
    WebGLColorBufferFloatName,
    WebGLCompressedTextureASTCName,
    WebGLCompressedTextureETCName,
    WebGLCompressedTextureETC1Name,
    WebGLCompressedTexturePVRTCName,
    WebGLCompressedTextureS3TCName,
    WebGLCompressedTextureS3TCsRGBName,
    WebGLDebugRendererInfoName,
    WebGLDebugShadersName,
    WebGLDepthTextureName,
    WebGLDrawBuffersName,
    WebGLDrawInstancedBaseVertexBaseInstanceName,
    WebGLGetBufferSubDataAsyncName,
    WebGLLoseContextName,
    WebGLMultiDrawName,
    WebGLMultiDrawInstancedName,
    WebGLMultiDrawInstancedBaseVertexBaseInstanceName,
    WebGLMultiviewName,
    WebGLPolygonModeName,
    WebGLProvokingVertexName,
    WebGLRenderSharedExponentName,
    WebGLShaderPixelLocalStorageName,
    WebGLStencilTexturingName,
    WebGLWebCodecsVideoFrameName,
}

/// `kWebGLExtensionNameCount`: the number of extension names. It is the last
/// entry of the C++ enum, and it is not an extension name itself.
pub const WEBGL_EXTENSION_NAME_COUNT: usize = 60;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_follows_the_last_name() {
        assert_eq!(
            WebGLExtensionName::WebGLWebCodecsVideoFrameName as usize + 1,
            WEBGL_EXTENSION_NAME_COUNT
        );
        assert_eq!(WebGLExtensionName::ANGLEInstancedArraysName as usize, 0);
    }
}
