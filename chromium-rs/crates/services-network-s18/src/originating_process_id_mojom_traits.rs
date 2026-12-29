// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/originating_process_id_mojom_traits.h`
//! and `.cc`: the union of `network::OriginatingProcessId`, the browser or a
//! renderer process.
//!
//! The C++ `Read` returns false where the process id is not a valid renderer
//! id. The C++ `renderer()` constructor has a DCHECK for the browser id (zero),
//! so a zero id is refused before it is made, as the test of the C++ expects.

use chromium_mojom::services::network::public::mojom::originating_process_id as wire;
use content_public_s1::id_type::IdType;
use services_network_s3::originating_process_id::OriginatingProcessId;
use services_network_s3::renderer_process_id::{RendererProcessId, RendererProcessTag};

/// `UnionTraits<OriginatingProcessIdDataView, OriginatingProcessId>::Write`.
/// A null process writes as its renderer id, which is the invalid id.
pub fn to_mojom(process: &OriginatingProcessId) -> wire::OriginatingProcessId {
    if process.is_browser() {
        wire::OriginatingProcessId::BrowserProcessId(wire::BrowserProcessId {})
    } else {
        wire::OriginatingProcessId::RendererProcessId(wire::RendererProcessId {
            process_id: process.renderer_process_id().value(),
        })
    }
}

/// `UnionTraits<OriginatingProcessIdDataView, OriginatingProcessId>::Read`.
/// `None` for an invalid renderer id, or the browser id as a renderer id.
pub fn from_mojom(input: &wire::OriginatingProcessId) -> Option<OriginatingProcessId> {
    match input {
        wire::OriginatingProcessId::BrowserProcessId(_) => Some(OriginatingProcessId::browser()),
        wire::OriginatingProcessId::RendererProcessId(renderer) => {
            let id: RendererProcessId =
                IdType::<RendererProcessTag, -1>::from_unsafe_value(renderer.process_id);
            if !id.is_valid() || id.value() == 0 {
                return None;
            }
            Some(OriginatingProcessId::renderer(id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(input: &OriginatingProcessId) -> Option<OriginatingProcessId> {
        from_mojom(&to_mojom(input))
    }

    #[test]
    fn browser_round_trips() {
        let input = OriginatingProcessId::browser();
        assert_eq!(round_trip(&input), Some(input));
    }

    #[test]
    fn renderer_round_trips() {
        let input = OriginatingProcessId::renderer(RendererProcessId::from_unsafe_value(1));
        assert!(input.is_valid());
        assert_eq!(round_trip(&input), Some(input));
    }

    #[test]
    fn invalid_renderer_is_refused() {
        let input = OriginatingProcessId::renderer(RendererProcessId::default());
        assert!(!input.is_valid());
        assert_eq!(round_trip(&input), None);
    }

    #[test]
    fn zero_renderer_is_refused() {
        let wire = wire::OriginatingProcessId::RendererProcessId(wire::RendererProcessId {
            process_id: 0,
        });
        assert_eq!(from_mojom(&wire), None);
    }

    #[test]
    fn invalid_default_is_refused() {
        let input = OriginatingProcessId::default();
        assert!(!input.is_valid());
        assert_eq!(round_trip(&input), None);
    }
}
