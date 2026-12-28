// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/web_transport_keying_material_params_mojom_traits.h`
//! and `.cc`: the struct `network::WebTransportKeyingMaterialParams` and its
//! traits. A read is refused if the label or the context is longer than the
//! exporter limit, or if the output length is zero or above the output limit.

use chromium_mojom::services::network::public::mojom::web_transport as wire;

/// `network::WebTransportKeyingMaterialParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebTransportKeyingMaterialParams {
    pub label: Vec<u8>,
    pub context: Vec<u8>,
    pub output_length: u32,
}

/// `StructTraits<WebTransportKeyingMaterialParamsDataView, ...>::Write`: the
/// getters, as a wire struct.
pub fn to_mojom(
    input: &WebTransportKeyingMaterialParams,
) -> wire::WebTransportKeyingMaterialParams {
    wire::WebTransportKeyingMaterialParams {
        label: input.label.clone(),
        context: input.context.clone(),
        output_length: input.output_length,
    }
}

/// `StructTraits<WebTransportKeyingMaterialParamsDataView, ...>::Read`. `None`
/// if a limit is exceeded or the output length is zero.
pub fn from_mojom(
    input: &wire::WebTransportKeyingMaterialParams,
) -> Option<WebTransportKeyingMaterialParams> {
    let out = WebTransportKeyingMaterialParams {
        label: input.label.clone(),
        context: input.context.clone(),
        output_length: input.output_length,
    };
    let max_input = wire::kWebTransportExporterMaxInputLength as usize;
    let valid = out.label.len() <= max_input
        && out.context.len() <= max_input
        && out.output_length > 0
        && out.output_length <= wire::kWebTransportExporterMaxOutputLength;
    valid.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_input(
        label_length: usize,
        context_length: usize,
        output_length: u32,
    ) -> wire::WebTransportKeyingMaterialParams {
        wire::WebTransportKeyingMaterialParams {
            label: vec![1; label_length],
            context: vec![2; context_length],
            output_length,
        }
    }

    #[test]
    fn valid_params_round_trip() {
        let output = from_mojom(&make_input(3, 2, 32)).expect("valid");
        assert_eq!(output.label, vec![1, 1, 1]);
        assert_eq!(output.context, vec![2, 2]);
        assert_eq!(output.output_length, 32);
        assert_eq!(to_mojom(&output), make_input(3, 2, 32));
    }

    #[test]
    fn rejects_oversized_label() {
        let max = wire::kWebTransportExporterMaxInputLength as usize;
        assert_eq!(from_mojom(&make_input(max + 1, 0, 1)), None);
    }

    #[test]
    fn rejects_oversized_context() {
        let max = wire::kWebTransportExporterMaxInputLength as usize;
        assert_eq!(from_mojom(&make_input(0, max + 1, 1)), None);
    }

    #[test]
    fn rejects_zero_output_length() {
        assert_eq!(from_mojom(&make_input(0, 0, 0)), None);
    }

    #[test]
    fn rejects_oversized_output_length() {
        assert_eq!(
            from_mojom(&make_input(
                0,
                0,
                wire::kWebTransportExporterMaxOutputLength + 1
            )),
            None
        );
    }
}
