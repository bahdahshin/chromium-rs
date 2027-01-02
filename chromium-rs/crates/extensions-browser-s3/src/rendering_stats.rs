// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/debug/rendering_stats.{h,cc}`.

use chromium_base::value::{Dict, Value};

/// Rendering statistics of the impl thread. The type is move-only in C++,
/// which Rust gives by default when the type is not `Clone`.
#[derive(Debug, Default)]
pub struct RenderingStats {
    pub visible_content_area: i64,
    pub approximated_visible_content_area: i64,
}

impl RenderingStats {
    /// `AsTraceableData`: the two areas as a traced record. The C++
    /// `TracedValue::SetInteger` takes an `int`, so each area is truncated to
    /// 32 bits as the implicit conversion does.
    pub fn as_traceable_data(&self) -> Dict {
        let mut record = Dict::new();
        record.insert(
            "visible_content_area".to_string(),
            Value::Int(self.visible_content_area as i32),
        );
        record.insert(
            "approximated_visible_content_area".to_string(),
            Value::Int(self.approximated_visible_content_area as i32),
        );
        record
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_stats_are_zero() {
        let stats = RenderingStats::default();
        assert_eq!(0, stats.visible_content_area);
        assert_eq!(0, stats.approximated_visible_content_area);
    }

    #[test]
    fn traceable_data_has_both_areas() {
        let stats = RenderingStats {
            visible_content_area: 12,
            approximated_visible_content_area: 34,
        };
        let data = stats.as_traceable_data();
        assert_eq!(2, data.len());
        assert_eq!(Some(&Value::Int(12)), data.get("visible_content_area"));
        assert_eq!(
            Some(&Value::Int(34)),
            data.get("approximated_visible_content_area")
        );
    }
}
