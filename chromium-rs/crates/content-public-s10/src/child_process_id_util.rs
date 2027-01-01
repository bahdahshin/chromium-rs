// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/child_process_id_util.h` and `.cc`.

use content_public_s1::child_process_id::ChildProcessId;
use services_network_s3::originating_process_id::OriginatingProcessId;
use services_network_s3::renderer_process_id::RendererProcessId;

/// `ToOriginatingProcessId`. Normalises an invalid input to an invalid output: an
/// invalid child process gives the default `OriginatingProcessId`, which is a
/// renderer with a null ID.
pub fn to_originating_process_id(process: ChildProcessId) -> OriginatingProcessId {
    if !process.is_valid() {
        return OriginatingProcessId::default();
    }
    OriginatingProcessId::renderer(to_renderer_process_id(process))
}

/// `ToRendererProcessId`. Normalises an invalid input to an invalid output.
pub fn to_renderer_process_id(process: ChildProcessId) -> RendererProcessId {
    if !process.is_valid() {
        return RendererProcessId::default();
    }
    RendererProcessId::from_unsafe_value(process.value())
}

/// `ToChildProcessId`.
pub fn to_child_process_id(process: RendererProcessId) -> ChildProcessId {
    ChildProcessId::from_unsafe_value(process.value())
}

/// `ToOriginatingProcessIdUnsafe`. The value 0 is the browser process.
pub fn to_originating_process_id_unsafe(process_id: i32) -> OriginatingProcessId {
    if process_id == 0 {
        return OriginatingProcessId::browser();
    }
    to_originating_process_id(ChildProcessId::from_unsafe_value(process_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_child_process_gives_invalid_output() {
        assert_eq!(
            to_originating_process_id(ChildProcessId::default()),
            OriginatingProcessId::default()
        );
        assert_eq!(
            to_renderer_process_id(ChildProcessId::default()),
            RendererProcessId::default()
        );
        assert!(!to_originating_process_id(ChildProcessId::default()).is_valid());
    }

    #[test]
    fn valid_child_process_maps_to_renderer() {
        let child = ChildProcessId::from_unsafe_value(7);
        assert_eq!(to_renderer_process_id(child).value(), 7);
        assert_eq!(to_child_process_id(to_renderer_process_id(child)), child);
        assert_eq!(
            to_originating_process_id(child),
            OriginatingProcessId::renderer(RendererProcessId::from_unsafe_value(7))
        );
    }

    #[test]
    fn unsafe_zero_is_the_browser_process() {
        assert!(to_originating_process_id_unsafe(0).is_browser());
        assert_eq!(to_originating_process_id_unsafe(9).get_unsafe_value(), 9);
    }
}
