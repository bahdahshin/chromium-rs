// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/variations_client.h`.

use chromium_mojom::components::variations::variations::VariationsHeaders;

/// Insulates the content layer from concepts like user sign in. There is one
/// client per profile.
pub trait VariationsClient {
    /// Whether the user is operating in an OffTheRecord context.
    fn is_off_the_record(&self) -> bool;

    /// The variations headers that may be appended to eligible requests to Google
    /// web properties. Implementations return `None` when
    /// [`Self::is_off_the_record`] is true.
    fn get_variations_headers(&self) -> Option<VariationsHeaders>;
}
