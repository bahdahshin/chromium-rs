// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/common/validation_utils.h` and `.cc`.
//!
//! These functions check a mojom value that arrives from another process and
//! convert it to the media type. They return `None` where the C++ returns
//! `nullptr`. The checks are stricter than the `TypeConverter`s of
//! [`crate::media_type_converters`] in some places, as in C++.
//!
//! The C++ `CHECK(decrypt_config)` of `ValidateAndConvertMojoDecryptConfig` is
//! the type of the argument here: the mojom value is not optional.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::media::mojo::mojom::media_types as mojom;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decoder_buffer_side_data::DecoderBufferSideData;
use media_base_s5::decrypt_config::DecryptConfig;

use crate::media_type_converters::{
    build_decrypt_config, eos_buffer_from_mojom, side_data_from_mojom, MojomTypeTraits,
};

/// The maximum number of spatial layers in a side data, as in C++.
const MAX_SPATIAL_LAYERS: usize = 3;

/// `ValidateAndConvertMojoDecryptConfig`. The constructor of the media type
/// has checks, and they are made here, so that an invalid value is `None`.
/// Subsamples are not limited here, as in C++.
pub fn validate_and_convert_mojo_decrypt_config(
    decrypt_config: mojom::DecryptConfig,
) -> Option<Box<DecryptConfig>> {
    build_decrypt_config(&decrypt_config)
}

/// `ValidateAndConvertMojoDecoderBufferSideData`.
pub fn validate_and_convert_mojo_decoder_buffer_side_data(
    side_data: Option<mojom::DecoderBufferSideData>,
    traits: &dyn MojomTypeTraits,
) -> Option<Box<DecoderBufferSideData>> {
    let side_data = side_data?;
    if side_data.spatial_layers.len() > MAX_SPATIAL_LAYERS {
        return None;
    }
    side_data_from_mojom(&side_data, traits)
}

/// `ValidateAndConvertMojoDecoderBuffer`.
pub fn validate_and_convert_mojo_decoder_buffer(
    decoder_buffer: Option<mojom::DecoderBuffer>,
    traits: &dyn MojomTypeTraits,
) -> Option<Rc<DecoderBuffer>> {
    let mojo_buffer = match decoder_buffer? {
        mojom::DecoderBuffer::Eos(eos) => return eos_buffer_from_mojom(&eos, traits),
        mojom::DecoderBuffer::Data(data) => data,
    };

    if mojo_buffer.duration != NO_TIMESTAMP
        && (mojo_buffer.duration < TimeDelta::ZERO || mojo_buffer.duration == INFINITE_DURATION)
    {
        return None;
    }

    let decrypt_config = match mojo_buffer.decrypt_config {
        None => None,
        Some(decrypt_config) => Some(validate_and_convert_mojo_decrypt_config(decrypt_config)?),
    };

    let side_data = match mojo_buffer.side_data {
        None => None,
        Some(side_data) => Some(validate_and_convert_mojo_decoder_buffer_side_data(
            Some(side_data),
            traits,
        )?),
    };

    let size = usize::try_from(mojo_buffer.data_size).ok()?;
    let mut media_buffer = DecoderBuffer::new(size);
    if let Some(side_data) = side_data {
        media_buffer.set_side_data(Some(side_data));
    }
    media_buffer.set_timestamp(mojo_buffer.timestamp);
    media_buffer.set_duration(mojo_buffer.duration);
    media_buffer.set_is_key_frame(mojo_buffer.is_key_frame);
    if let Some(decrypt_config) = decrypt_config {
        media_buffer.set_decrypt_config(Some(decrypt_config));
    }
    Some(Rc::new(media_buffer))
}
