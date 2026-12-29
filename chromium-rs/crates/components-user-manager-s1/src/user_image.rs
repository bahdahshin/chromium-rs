// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/user_manager/user_image/user_image.h` and `user_image.cc`: a
//! still image of a user and its bytes for WebUI.
//!
//! The functions that encode a bitmap, and that create the stub image from the
//! resource bundle, are not ported. See the crate documentation.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

/// `UserImage::ImageFormat`: the format of the bytes representation. PNG can
/// have a transparent background, which JPEG cannot. The discriminants are
/// those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ImageFormat {
    Jpeg = 0,
    Png = 1,
    #[default]
    Unknown = 2,
    /// Useful when the image is external and animated.
    Webp = 3,
}

/// `UserImage::Type`: special values that are used instead of the default
/// image indices.
pub struct Type;

impl Type {
    /// `kInvalid`.
    pub const INVALID: i32 = -3;
    /// `kProfile`: the user profile image is used as the user image.
    pub const PROFILE: i32 = -2;
    /// `kExternal`: a user-selected file or photo is used as the user image.
    pub const EXTERNAL: i32 = -1;
}

/// Wrapper class storing a still image and its bytes representation for WebUI
/// in a web-compatible format such as JPEG.
#[derive(Clone, Default)]
pub struct UserImage {
    image: ImageSkia,
    // `scoped_refptr<base::RefCountedBytes>`: the bytes are shared.
    image_bytes: Option<Rc<Vec<u8>>>,
    url: GURL,
    // If the image was loaded from a local file, its path is stored here.
    file_path: PathBuf,
    is_safe_format: bool,
    image_format: ImageFormat,
}

impl UserImage {
    /// `UserImage(const gfx::ImageSkia& image)`: a still frame without any
    /// bytes representation.
    pub fn from_image(image: ImageSkia) -> UserImage {
        UserImage {
            image,
            ..UserImage::default()
        }
    }

    /// `UserImage(image, image_bytes, image_format)`: a still frame and its
    /// bytes representation.
    pub fn from_image_and_bytes(
        image: ImageSkia,
        image_bytes: Rc<Vec<u8>>,
        image_format: ImageFormat,
    ) -> UserImage {
        UserImage {
            image,
            image_bytes: Some(image_bytes),
            image_format,
            ..UserImage::default()
        }
    }

    /// `image()`: the still frame.
    pub fn image(&self) -> &ImageSkia {
        &self.image
    }

    /// `has_image_bytes()`: true if there is a bytes representation.
    pub fn has_image_bytes(&self) -> bool {
        self.image_bytes.is_some()
    }

    /// `image_bytes()`: the bytes representation, if any.
    pub fn image_bytes(&self) -> Option<Rc<Vec<u8>>> {
        self.image_bytes.clone()
    }

    /// `image_format()`: the format of the bytes representation.
    pub fn image_format(&self) -> ImageFormat {
        self.image_format
    }

    /// `set_url()`: the URL from which the image was downloaded.
    pub fn set_url(&mut self, url: GURL) {
        self.url = url;
    }

    /// `url()`: the URL from which the image was downloaded, if any.
    pub fn url(&self) -> GURL {
        self.url.clone()
    }

    /// `is_safe_format()`: true if the bytes are in a format that is safe to
    /// decode on the login screen.
    pub fn is_safe_format(&self) -> bool {
        self.is_safe_format
    }

    /// `MarkAsSafe()`.
    pub fn mark_as_safe(&mut self) {
        self.is_safe_format = true;
    }

    /// `file_path()`: the path of the local file, if the image was loaded from
    /// one.
    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    /// `set_file_path()`.
    pub fn set_file_path(&mut self, file_path: PathBuf) {
        self.file_path = file_path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_image_or_bytes() {
        let image = UserImage::default();
        assert!(image.image().is_null());
        assert!(!image.has_image_bytes());
        assert!(image.image_bytes().is_none());
        assert_eq!(image.image_format(), ImageFormat::Unknown);
        assert!(!image.is_safe_format());
        assert_eq!(image.file_path(), Path::new(""));
    }

    #[test]
    fn image_format_discriminants() {
        assert_eq!(ImageFormat::Jpeg as i32, 0);
        assert_eq!(ImageFormat::Png as i32, 1);
        assert_eq!(ImageFormat::Unknown as i32, 2);
        assert_eq!(ImageFormat::Webp as i32, 3);
    }

    #[test]
    fn type_constants() {
        assert_eq!(Type::INVALID, -3);
        assert_eq!(Type::PROFILE, -2);
        assert_eq!(Type::EXTERNAL, -1);
    }

    #[test]
    fn bytes_are_kept_with_their_format() {
        let bytes = Rc::new(vec![1, 2, 3]);
        let image =
            UserImage::from_image_and_bytes(ImageSkia::default(), bytes.clone(), ImageFormat::Png);
        assert!(image.has_image_bytes());
        assert_eq!(image.image_format(), ImageFormat::Png);
        assert_eq!(image.image_bytes().as_deref(), Some(&vec![1, 2, 3]));
    }

    #[test]
    fn mark_as_safe_and_file_path() {
        let mut image = UserImage::from_image(ImageSkia::default());
        image.mark_as_safe();
        assert!(image.is_safe_format());
        image.set_file_path(PathBuf::from("/tmp/avatar.png"));
        assert_eq!(image.file_path(), Path::new("/tmp/avatar.png"));
    }
}
