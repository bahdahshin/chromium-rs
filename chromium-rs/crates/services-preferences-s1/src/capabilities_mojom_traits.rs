// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/capabilities_mojom_traits.h`
//! and `.cc`: the `StructTraits` between `on_device_model::Capabilities` and
//! its mojom struct. The mojom struct has one flag for each capability.

use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};

/// `StructTraits<CapabilitiesDataView, Capabilities>::image_input`.
pub fn image_input(capabilities: &Capabilities) -> bool {
    capabilities.contains(&CapabilityFlags::ImageInput)
}

/// `StructTraits<CapabilitiesDataView, Capabilities>::audio_input`.
pub fn audio_input(capabilities: &Capabilities) -> bool {
    capabilities.contains(&CapabilityFlags::AudioInput)
}

/// `StructTraits<CapabilitiesDataView, Capabilities>::thinking`.
pub fn thinking(capabilities: &Capabilities) -> bool {
    capabilities.contains(&CapabilityFlags::Thinking)
}

/// `StructTraits<CapabilitiesDataView, Capabilities>::Read`. The read clears
/// `out` and then adds the capabilities that the mojom struct sets. It cannot
/// fail, so it returns true.
pub fn read(data: &mojom::Capabilities, out: &mut Capabilities) -> bool {
    out.clear();
    if data.image_input {
        out.insert(CapabilityFlags::ImageInput);
    }
    if data.audio_input {
        out.insert(CapabilityFlags::AudioInput);
    }
    if data.thinking {
        out.insert(CapabilityFlags::Thinking);
    }
    true
}

/// The mojom form of `capabilities`, with the getters `image_input`,
/// `audio_input` and `thinking`.
pub fn capabilities_to_mojom(capabilities: &Capabilities) -> mojom::Capabilities {
    mojom::Capabilities {
        image_input: image_input(capabilities),
        audio_input: audio_input(capabilities),
        thinking: thinking(capabilities),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_sets_the_flags_of_the_mojom_struct() {
        let mut out = Capabilities::new();
        out.insert(CapabilityFlags::Thinking);
        let data = mojom::Capabilities {
            image_input: true,
            audio_input: false,
            thinking: true,
        };
        assert!(read(&data, &mut out));
        assert_eq!(
            out,
            Capabilities::from([CapabilityFlags::ImageInput, CapabilityFlags::Thinking])
        );
        assert!(image_input(&out));
        assert!(!audio_input(&out));
        assert!(thinking(&out));
    }

    #[test]
    fn to_mojom_round_trips() {
        let caps = Capabilities::from([CapabilityFlags::AudioInput]);
        let data = capabilities_to_mojom(&caps);
        assert_eq!(
            data,
            mojom::Capabilities {
                image_input: false,
                audio_input: true,
                thinking: false,
            }
        );
        let mut back = Capabilities::new();
        assert!(read(&data, &mut back));
        assert_eq!(back, caps);
    }
}
