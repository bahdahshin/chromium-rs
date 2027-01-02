// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/renderer_process_id_mojom_traits.{h,cc}`.

use services_network_s3::renderer_process_id::RendererProcessId;

/// `process_id`: the raw id, as the wire carries it.
pub fn process_id(id: RendererProcessId) -> i32 {
    id.get_unsafe_value()
}

/// `StructTraits<RendererProcessIdDataView, RendererProcessId>::Read`. Only a
/// positive id is accepted: zero, negative values and the null id are not.
pub fn read(raw_process_id: i32) -> Option<RendererProcessId> {
    // The C++ rejects 0 and every negative value, which is stricter than
    // `is_null()`.
    if raw_process_id <= 0 {
        return None;
    }
    let process_id = RendererProcessId::from_unsafe_value(raw_process_id);
    // Additional validity check in case the definition of `is_null()` changes.
    if process_id.get_unsafe_value() == -1 {
        return None;
    }
    Some(process_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_process_valid() {
        let input = RendererProcessId::from_unsafe_value(1);
        assert!(input.is_valid());
        let output = read(process_id(input)).expect("valid");
        assert_eq!(input, output);
    }

    #[test]
    fn renderer_process_browser() {
        // The browser process has id 0, which is never sent. The C++ test
        // checks `EXPECT_FALSE(in)` only in builds without DCHECK, and skips
        // itself when DCHECK is on; this port does not assert the truth value
        // of `RendererProcessId(0)`, which `IdType` does not define.
        assert_eq!(read(0), None);
    }

    #[test]
    fn renderer_process_negative() {
        // Negative values are not invalid in the process, but they are not sent.
        assert!(RendererProcessId::from_unsafe_value(-2).is_valid());
        assert_eq!(read(-2), None);
    }

    #[test]
    fn renderer_process_invalid() {
        assert!(!RendererProcessId::default().is_valid());
        assert_eq!(read(-1), None);
    }
}
