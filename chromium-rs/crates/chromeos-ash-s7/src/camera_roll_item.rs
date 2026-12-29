// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_item.{h,cc}`: one item of
//! the phone's camera roll, with its metadata and decoded thumbnail.
//!
//! ## Differences from the C++
//! - The C++ copy constructor and assignment are the default ones, so a Rust
//!   `Clone` is the same.
//! - `operator==` compares the key, MIME type, modification time, size and file
//!   name, as the C++ does. The thumbnail and the unknown fields are not compared.

use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::CameraRollItemMetadata;
use ui_gfx_s1::image::Image;

/// `ash::phonehub::CameraRollItem`.
#[derive(Clone, Default)]
pub struct CameraRollItem {
    metadata: CameraRollItemMetadata,
    thumbnail: Image,
}

impl CameraRollItem {
    /// `CameraRollItem(metadata, thumbnail)`.
    pub fn new(metadata: CameraRollItemMetadata, thumbnail: Image) -> Self {
        Self {
            metadata,
            thumbnail,
        }
    }

    /// `metadata()`: the metadata of this item.
    pub fn metadata(&self) -> &CameraRollItemMetadata {
        &self.metadata
    }

    /// `thumbnail()`: the decoded thumbnail of this item.
    pub fn thumbnail(&self) -> &Image {
        &self.thumbnail
    }
}

impl PartialEq for CameraRollItem {
    /// `operator==`: true iff both items have the same metadata values.
    fn eq(&self, other: &Self) -> bool {
        self.metadata.key == other.metadata.key
            && self.metadata.mime_type == other.metadata.mime_type
            && self.metadata.last_modified_millis == other.metadata.last_modified_millis
            && self.metadata.file_size_bytes == other.metadata.file_size_bytes
            && self.metadata.file_name == other.metadata.file_name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::{Bitmap, ImageInfo};
    use ui_gfx_s1::image_skia::ImageSkia;

    /// `CreateTestImage()`: a 1x1 image. The C++ `gfx::test::CreateImageSkia`
    /// fills it with a colour; the tests do not look at the pixels.
    fn create_test_image() -> Image {
        let bitmap = Bitmap::new(ImageInfo::n32_premul(1, 1)).expect("1x1 bitmap");
        let mut image_skia = ImageSkia::create_from_1x_bitmap(bitmap).expect("1x1 image");
        image_skia.make_thread_safe();
        Image::from_image_skia(image_skia)
    }

    fn metadata(
        key: &str,
        mime: &str,
        millis: i64,
        size: i64,
        name: &str,
    ) -> CameraRollItemMetadata {
        CameraRollItemMetadata {
            key: key.to_string(),
            mime_type: mime.to_string(),
            last_modified_millis: millis,
            file_size_bytes: size,
            file_name: name.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn items_match() {
        let metadata_1 = metadata("key1", "image/png", 123456789, 123456789, "FakeImage.png");
        let metadata_2 = metadata("key1", "image/png", 123456789, 123456789, "FakeImage.png");

        let item_1 = CameraRollItem::new(metadata_1, create_test_image());
        let item_2 = CameraRollItem::new(metadata_2, create_test_image());

        assert!(item_1 == item_2);
        assert!(!(item_1 != item_2));
    }

    #[test]
    fn items_do_not_match() {
        let metadata_1 = metadata("key1", "image/png", 123456789, 123456789, "FakeImage.png");
        let metadata_2 = metadata("key2", "video/mp4", 987654321, 987654321, "FakeVideo.mp4");

        let item_1 = CameraRollItem::new(metadata_1, create_test_image());
        let item_2 = CameraRollItem::new(metadata_2, create_test_image());

        assert!(!(item_1 == item_2));
        assert!(item_1 != item_2);
    }
}
