// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of the tracing API that the `WriteIntoTrace` functions use.
//! The tracing system itself is not ported. A caller that wants the values
//! implements this trait for its own dictionary.

/// A dictionary that trace values are written into, in the order given.
pub trait TracedDictionary {
    /// Adds a named floating-point value.
    fn add_float(&mut self, name: &str, value: f32);
}
