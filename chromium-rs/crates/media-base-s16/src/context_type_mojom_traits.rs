// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/context_type_mojom_traits.h`.
//!
//! The enum traits of `gpu::ContextType`. `OPENGLES3` is not serialized, as
//! there are no production usages of it, and it is planned to be removed. Its
//! C++ `NOTREACHED()` is `None` here.

use chromium_mojom::gpu::ipc::common::context_type::ContextType as MojomContextType;
use gpu_command_buffer_s3::context_creation_attribs::ContextType;

/// `EnumTraits::ToMojom`. `None` for `OPENGLES3`, which is never sent.
pub fn context_type_to_mojom(context_type: ContextType) -> Option<MojomContextType> {
    match context_type {
        ContextType::Webgl1 => Some(MojomContextType::kWebGL1),
        ContextType::Webgl2 => Some(MojomContextType::kWebGL2),
        ContextType::Opengles2 => Some(MojomContextType::kOpenGLES2),
        ContextType::Opengles3 => None,
    }
}

/// `EnumTraits::FromMojom`.
pub fn context_type_from_mojom(context_type: MojomContextType) -> ContextType {
    match context_type {
        MojomContextType::kWebGL1 => ContextType::Webgl1,
        MojomContextType::kWebGL2 => ContextType::Webgl2,
        MojomContextType::kOpenGLES2 => ContextType::Opengles2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_the_serialized_values() {
        for value in [
            ContextType::Webgl1,
            ContextType::Webgl2,
            ContextType::Opengles2,
        ] {
            let mojom = context_type_to_mojom(value);
            assert_eq!(mojom.map(context_type_from_mojom), Some(value));
        }
    }

    #[test]
    fn opengles3_is_not_serialized() {
        assert_eq!(context_type_to_mojom(ContextType::Opengles3), None);
    }
}
