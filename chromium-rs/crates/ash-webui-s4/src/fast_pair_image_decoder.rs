// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/repository/fast_pair/fast_pair_image_decoder.{h,cc}`.
//!
//! The class has only pure virtual methods. The constructor and destructor of
//! the `.cc` file have nothing to do, so the port is the trait
//! [`FastPairImageDecoder`] alone.

use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

/// `FastPairImageDecoder::DecodeImageCallback`.
pub type DecodeImageCallback = Box<dyn FnOnce(Image)>;

/// `ash::quick_pair::FastPairImageDecoder`: decodes the images of the devices
/// shown in the notifications, either from a URL or from encoded bytes.
pub trait FastPairImageDecoder {
    /// `DecodeImageFromUrl`: fetches and decodes the image at `image_url`.
    fn decode_image_from_url(
        &self,
        image_url: &GURL,
        resize_to_notification_size: bool,
        on_image_decoded_callback: DecodeImageCallback,
    );

    /// `DecodeImage`: decodes the encoded image bytes.
    fn decode_image(
        &self,
        encoded_image_bytes: &[u8],
        resize_to_notification_size: bool,
        on_image_decoded_callback: DecodeImageCallback,
    );
}
