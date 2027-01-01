// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A SeaPen image, from `ash/public/cpp/wallpaper/sea_pen_image.h` and `.cc`.

/// A simplified version of a Manta API response with only the relevant fields
/// for SeaPen wallpaper. Not copyable, as in C++.
#[derive(Debug, PartialEq, Eq)]
pub struct SeaPenImage {
    /// The image data encoded in jpg format. Binary data, so it is bytes.
    pub jpg_bytes: Vec<u8>,
    /// A unique identifier for this image. Set by the Manta API.
    pub id: u32,
    /// The prompt used to generate the image. This is not always the same as
    /// the user-provided prompt.
    pub generative_prompt: String,
}

impl SeaPenImage {
    /// The constructor. Pass an empty `generative_prompt` when there is none,
    /// as the C++ default argument does.
    pub fn new(jpg_bytes: Vec<u8>, id: u32, generative_prompt: String) -> Self {
        SeaPenImage {
            jpg_bytes,
            id,
            generative_prompt,
        }
    }
}
