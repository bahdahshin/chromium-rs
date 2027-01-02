// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/autofill_image_fetcher_base.h`,
//! an interface. The image type is the associated type [`AutofillImageFetcherBase::Image`],
//! which is `gfx::Image` in C++.

use url_s2::gurl::GURL;

/// `AutofillImageFetcherBase::ImageType`: the kinds of images the fetcher
/// supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImageType {
    /// Art images of credit cards, in the payments bottom sheet.
    CreditCardArtImage,
    /// Bank account icons, in the financial account management UI.
    PixAccountImage,
    /// Icons of Google Wallet items that cannot be used for payments.
    ValuableImage,
}

/// `AutofillImageFetcherBase::ImageSize`: the sizes of the credit card and bank
/// account art images.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ImageSize {
    /// The small size.
    Small = 0,
    /// The large size.
    Large = 1,
    /// The square size.
    Square = 2,
}

/// `autofill::AutofillImageFetcherBase`: fetches the images that autofill shows.
pub trait AutofillImageFetcherBase {
    /// The type of the fetched images, `gfx::Image`.
    type Image;

    /// Starts fetching the credit card art images for `image_urls`, in each of
    /// `image_sizes`. Images that are already fetched are not fetched again.
    fn fetch_credit_card_art_images_for_urls(
        &mut self,
        image_urls: &[GURL],
        image_sizes: &[ImageSize],
    );

    /// Fetches the images for `image_urls`, treats them as Pix account images,
    /// and caches them in memory.
    fn fetch_pix_account_images_for_urls(&mut self, image_urls: &[GURL]);

    /// Starts fetching the valuable images for `image_urls`. Images that are
    /// already fetched are not fetched again.
    fn fetch_valuable_images_for_urls(&mut self, image_urls: &[GURL]);

    /// The cached image for `image_url`, if it was fetched. Otherwise `None`.
    fn get_cached_image_for_url(
        &self,
        image_url: &GURL,
        image_type: ImageType,
    ) -> Option<&Self::Image>;
}
