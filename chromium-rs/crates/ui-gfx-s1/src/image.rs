// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image.h` and `image.cc`, with the internals they use from
//! `image_internal.h` and `image_internal.cc`, `image_png_rep.h` and
//! `image_png_rep.cc`, and the platform-independent PNG helpers from
//! `image_generic.cc`. The last three are not in this slice; `Image` needs them,
//! so they are ported here.
//!
//! An `Image` holds one or more representations of the same picture, and it
//! converts between them when asked. Images are cheap to clone, and clones share
//! the representations. The Cocoa and CocoaTouch types exist only on Apple
//! platforms, so this crate never makes one.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use third_party_api::skia::{self, Bitmap, ImageInfo};

use crate::geometry::Size;
use crate::image_skia::ImageSkia;
use crate::image_skia_rep::{erase_n32, ImageSkiaRep};
use crate::image_skia_source::ImageSkiaSource;
use crate::services::png_codec;

/// `Image::RepresentationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RepresentationType {
    /// `NSImage`. Apple only.
    Cocoa,
    /// `UIImage`. iOS only.
    CocoaTouch,
    /// `ImageSkia`.
    Skia,
    /// PNG bytes, one per scale.
    Png,
}

/// `gfx::ImagePNGRep`: PNG bytes for one scale.
#[derive(Clone, Debug)]
pub struct ImagePngRep {
    /// The PNG bytes. `None` for no data, as a null `scoped_refptr`.
    pub raw_data: Option<Rc<[u8]>>,
    /// The scale the bytes are for.
    pub scale: f32,
}

impl Default for ImagePngRep {
    /// No data, at scale 1.0.
    fn default() -> Self {
        Self {
            raw_data: None,
            scale: 1.0,
        }
    }
}

impl ImagePngRep {
    /// A rep of `raw_data`, for `scale`.
    pub fn new(raw_data: Option<Rc<[u8]>>, scale: f32) -> Self {
        Self { raw_data, scale }
    }

    /// Width and height in pixels. The PNG is decoded to find them. `(0, 0)` if
    /// there is no data or it does not decode.
    pub fn size(&self) -> Size {
        let Some(data) = &self.raw_data else {
            return Size::default();
        };
        decode_png(data).map_or_else(Size::default, |bitmap| {
            Size::new(bitmap.width(), bitmap.height())
        })
    }
}

/// `gfx::PNGCodec::Decode`: the installed codec's decode, where a null bitmap
/// means failure. `None` if no codec is installed.
fn decode_png(data: &[u8]) -> Option<Bitmap> {
    png_codec()?.decode(data).filter(|bitmap| !bitmap.is_null())
}

/// `ImageRepPNG`: the PNG reps of an image, and a cache of its size.
#[derive(Default)]
struct ImageRepPng {
    image_reps: Vec<ImagePngRep>,
    /// The size of the 1x rep. The PNG is decoded only once.
    size_cache: Cell<Option<Size>>,
}

impl ImageRepPng {
    fn new(image_reps: Vec<ImagePngRep>) -> Self {
        Self {
            image_reps,
            size_cache: Cell::new(None),
        }
    }

    /// The size of the first 1x rep, or `(0, 0)` if there is none.
    fn size(&self) -> Size {
        if let Some(size) = self.size_cache.get() {
            return size;
        }
        let size = self
            .image_reps
            .iter()
            .find(|rep| rep.scale == 1.0)
            .map_or_else(Size::default, ImagePngRep::size);
        self.size_cache.set(Some(size));
        size
    }
}

/// `ImageRepSkia`: an `ImageSkia`.
struct ImageRepSkia {
    image: ImageSkia,
}

/// `internal::ImageRep`: one representation of an image.
enum ImageRep {
    Png(ImageRepPng),
    Skia(ImageRepSkia),
}

impl ImageRep {
    fn width(&self) -> i32 {
        self.size().width()
    }

    fn height(&self) -> i32 {
        self.size().height()
    }

    fn size(&self) -> Size {
        match self {
            Self::Png(png) => png.size(),
            Self::Skia(skia) => skia.image.size(),
        }
    }

    /// The `ImageSkia`, if this is a Skia rep.
    fn image_skia(&self) -> Option<ImageSkia> {
        match self {
            Self::Skia(skia) => Some(skia.image.clone()),
            Self::Png(_) => None,
        }
    }

    /// The PNG reps, if this is a PNG rep.
    fn png_reps(&self) -> Option<&[ImagePngRep]> {
        match self {
            Self::Png(png) => Some(&png.image_reps),
            Self::Skia(_) => None,
        }
    }
}

/// `internal::ImageStorage`: the representations of an image. Shared by all
/// copies of an `Image`.
struct ImageStorage {
    default_type: RepresentationType,
    /// Each type has at most one representation.
    representations: RefCell<BTreeMap<RepresentationType, Rc<ImageRep>>>,
}

impl ImageStorage {
    fn new(default_type: RepresentationType) -> Self {
        Self {
            default_type,
            representations: RefCell::new(BTreeMap::new()),
        }
    }

    fn default_representation_type(&self) -> RepresentationType {
        self.default_type
    }

    fn has_representation(&self, rep_type: RepresentationType) -> bool {
        self.representations.borrow().contains_key(&rep_type)
    }

    fn representation_count(&self) -> usize {
        self.representations.borrow().len()
    }

    /// The representation of `rep_type`, if there is one.
    fn get_representation(&self, rep_type: RepresentationType) -> Option<Rc<ImageRep>> {
        self.representations.borrow().get(&rep_type).cloned()
    }

    /// Stores `rep`, and returns it. `None` if a rep of its type is already stored,
    /// which the C++ CHECKs against; the stored one is kept.
    fn add_representation(&self, rep: ImageRep) -> Option<Rc<ImageRep>> {
        let rep_type = match &rep {
            ImageRep::Png(_) => RepresentationType::Png,
            ImageRep::Skia(_) => RepresentationType::Skia,
        };
        let mut representations = self.representations.borrow_mut();
        if representations.contains_key(&rep_type) {
            return None;
        }
        let rep = Rc::new(rep);
        representations.insert(rep_type, Rc::clone(&rep));
        Some(rep)
    }
}

/// An image in one or more formats. An empty image has no representations.
///
/// The C++ crashes on the methods that need a representation of an empty image.
/// Those return `None` here, or an empty value.
#[derive(Clone, Default)]
pub struct Image {
    storage: Option<Rc<ImageStorage>>,
}

impl PartialEq for Image {
    /// True if both are backed by the same storage. Two empty images are equal.
    fn eq(&self, other: &Self) -> bool {
        match (&self.storage, &other.storage) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Image {
    /// An image with the PNG reps `image_reps`. Reps with no data, or with empty
    /// data, are dropped. An image with none left is empty.
    pub fn from_png_reps(image_reps: &[ImagePngRep]) -> Self {
        let filtered: Vec<ImagePngRep> = image_reps
            .iter()
            .filter(|rep| rep.raw_data.as_ref().is_some_and(|data| !data.is_empty()))
            .cloned()
            .collect();
        if filtered.is_empty() {
            return Self::default();
        }
        let storage = ImageStorage::new(RepresentationType::Png);
        storage.add_representation(ImageRep::Png(ImageRepPng::new(filtered)));
        Self {
            storage: Some(Rc::new(storage)),
        }
    }

    /// An image with `image` as its default representation. An empty `ImageSkia`
    /// gives an empty image.
    pub fn from_image_skia(image: ImageSkia) -> Self {
        if image.is_null() {
            return Self::default();
        }
        let storage = ImageStorage::new(RepresentationType::Skia);
        storage.add_representation(ImageRep::Skia(ImageRepSkia { image }));
        Self {
            storage: Some(Rc::new(storage)),
        }
    }

    /// An image from a 1x bitmap. The bitmap is not scaled. `None` if it is not
    /// N32, which the C++ CHECKs against.
    pub fn create_from_1x_bitmap(bitmap: Bitmap) -> Option<Self> {
        ImageSkia::create_from_1x_bitmap(bitmap).map(Self::from_image_skia)
    }

    /// An image from 1x PNG bytes. Empty input gives an empty image.
    pub fn create_from_1x_png_bytes(input: &[u8]) -> Self {
        if input.is_empty() {
            return Self::default();
        }
        Self::create_from_1x_png_memory(Some(Rc::from(input)))
    }

    /// An image from 1x PNG bytes that are already shared. Missing or empty data
    /// gives an empty image.
    pub fn create_from_1x_png_memory(input: Option<Rc<[u8]>>) -> Self {
        match input {
            Some(data) if !data.is_empty() => {
                Self::from_png_reps(&[ImagePngRep::new(Some(data), 1.0)])
            }
            _ => Self::default(),
        }
    }

    /// The pixels of the image. The bitmap is created and kept for the image's
    /// lifetime. `None` for an empty image.
    pub fn to_sk_bitmap(&self) -> Option<Rc<Bitmap>> {
        self.to_image_skia().map(|image| image.bitmap())
    }

    /// The `ImageSkia` of the image. It is created and kept for the image's
    /// lifetime. `None` for an empty image.
    ///
    /// The clone returned shares its storage with the one kept, so changes to one
    /// are seen by the other.
    pub fn to_image_skia(&self) -> Option<ImageSkia> {
        let storage = self.storage()?;
        if let Some(rep) = storage.get_representation(RepresentationType::Skia) {
            return rep.image_skia();
        }
        let image = match storage.default_representation_type() {
            RepresentationType::Png => {
                let png = storage.get_representation(RepresentationType::Png)?;
                image_skia_from_png(png.png_reps()?)
            }
            // Only Apple platforms make these, and then the Skia rep is the one
            // made from them. The C++ NOTREACHEDs here.
            RepresentationType::Cocoa
            | RepresentationType::CocoaTouch
            | RepresentationType::Skia => return None,
        };
        self.add_representation(ImageRep::Skia(ImageRepSkia {
            image: image.clone(),
        }));
        Some(image)
    }

    /// The raw PNG bytes of the 1x representation, created if needed. Empty bytes
    /// if the image is empty or has no 1x data. Never `None`.
    pub fn as_1x_png_bytes(&self) -> Rc<[u8]> {
        let Some(storage) = self.storage() else {
            return empty_bytes();
        };
        if let Some(png) = storage.get_representation(RepresentationType::Png) {
            return png
                .png_reps()
                .unwrap_or(&[])
                .iter()
                .find(|rep| rep.scale == 1.0)
                .and_then(|rep| rep.raw_data.clone())
                .unwrap_or_else(empty_bytes);
        }
        let png_bytes = match storage.default_representation_type() {
            RepresentationType::Skia => storage
                .get_representation(RepresentationType::Skia)
                .and_then(|rep| rep.image_skia())
                .and_then(|image| get_1x_png_bytes_from_image_skia(&image)),
            // See `to_image_skia`.
            RepresentationType::Png
            | RepresentationType::Cocoa
            | RepresentationType::CocoaTouch => None,
        };
        match png_bytes.filter(|bytes| !bytes.is_empty()) {
            None => {
                // Remember that there are no bytes, so that the conversion is not
                // tried again each time.
                self.add_representation(ImageRep::Png(ImageRepPng::default()));
                empty_bytes()
            }
            Some(bytes) => {
                // Only the 1x bytes are kept. Other scales are not converted.
                let rep = ImagePngRep::new(Some(Rc::clone(&bytes)), 1.0);
                self.add_representation(ImageRep::Png(ImageRepPng::new(vec![rep])));
                bytes
            }
        }
    }

    /// A copy of the pixels. An empty bitmap for an empty image.
    pub fn as_bitmap(&self) -> Bitmap {
        self.to_sk_bitmap()
            .map(|bitmap| (*bitmap).clone())
            .unwrap_or_default()
    }

    /// The `ImageSkia` of the image, which shares storage with the one kept. An
    /// empty `ImageSkia` for an empty image.
    pub fn as_image_skia(&self) -> ImageSkia {
        self.to_image_skia().unwrap_or_default()
    }

    /// True if the image has a representation of `rep_type`.
    pub fn has_representation(&self, rep_type: RepresentationType) -> bool {
        self.storage()
            .is_some_and(|storage| storage.has_representation(rep_type))
    }

    /// The number of representations.
    pub fn representation_count(&self) -> usize {
        self.storage()
            .map_or(0, |storage| storage.representation_count())
    }

    /// True if the image has no representations.
    pub fn is_empty(&self) -> bool {
        self.representation_count() == 0
    }

    /// Width in DIP, or 0 for an empty image.
    pub fn width(&self) -> i32 {
        self.default_rep().map_or(0, |rep| rep.width())
    }

    /// Height in DIP, or 0 for an empty image.
    pub fn height(&self) -> i32 {
        self.default_rep().map_or(0, |rep| rep.height())
    }

    /// Size in DIP, or 0 by 0 for an empty image.
    pub fn size(&self) -> Size {
        self.default_rep()
            .map_or_else(Size::default, |rep| rep.size())
    }

    /// The type of the representation the image was made from. `None` for an empty
    /// image.
    fn default_representation_type(&self) -> Option<RepresentationType> {
        self.storage()
            .map(|storage| storage.default_representation_type())
    }

    /// The representation of `rep_type`. `None` if there is none, or if the image is
    /// empty. The C++ crashes when a rep it needs is missing (`must_exist`). Here
    /// the callers only ask for the default type, which always exists.
    fn get_representation(&self, rep_type: RepresentationType) -> Option<Rc<ImageRep>> {
        self.storage()?.get_representation(rep_type)
    }

    /// Stores `rep` as a representation of its type. Returns it, or `None` if the
    /// image is empty or already has one of that type.
    fn add_representation(&self, rep: ImageRep) -> Option<Rc<ImageRep>> {
        self.storage()?.add_representation(rep)
    }

    /// The default representation, if the image is not empty.
    fn default_rep(&self) -> Option<Rc<ImageRep>> {
        let rep_type = self.default_representation_type()?;
        self.get_representation(rep_type)
    }

    fn storage(&self) -> Option<&ImageStorage> {
        self.storage.as_deref()
    }
}

/// `image_generic.cc`: the `ImageSkia` for a list of PNG reps. A red 16x16 image
/// if the list is empty or any rep does not decode, so that the failure shows.
pub fn image_skia_from_png(image_png_reps: &[ImagePngRep]) -> ImageSkia {
    if image_png_reps.is_empty() {
        return error_image_skia();
    }
    let mut source = PngImageSource::default();
    for png_rep in image_png_reps {
        if !source.add_png_data(png_rep) {
            return error_image_skia();
        }
    }
    let size = source.size;
    if size.is_empty() {
        return error_image_skia();
    }
    ImageSkia::with_source_size(Box::new(source), size)
}

/// `image_generic.cc`: the 1x PNG bytes of `image`, encoded with the installed
/// codec. `None` if the 1x rep is not there, or cannot be encoded.
pub fn get_1x_png_bytes_from_image_skia(image: &ImageSkia) -> Option<Rc<[u8]>> {
    let rep = image.get_representation(1.0);
    if rep.scale() != 1.0 {
        return None;
    }
    let bytes = png_codec()?.encode(rep.get_bitmap(), false)?;
    Some(Rc::from(bytes))
}

/// A 16x16 opaque red image, which shows that a PNG did not decode.
fn error_image_skia() -> ImageSkia {
    let mut bitmap = Bitmap::new(ImageInfo::n32_premul(16, 16)).unwrap_or_default();
    erase_n32(&mut bitmap, skia::color_set_argb(0xff, 0xff, 0x00, 0x00));
    ImageSkia::from_rep(ImageSkiaRep::from_bitmap(bitmap, 1.0).unwrap_or_default())
}

/// Bytes with no data, which is what the C++ returns when there is none.
fn empty_bytes() -> Rc<[u8]> {
    Rc::from(Vec::new())
}

/// `ImageSkiaSource` for PNG data: one rep per scale, from the decoded PNGs.
#[derive(Default)]
struct PngImageSource {
    /// Sorted by scale, with one rep per scale. A later rep of the same scale is
    /// dropped.
    image_skia_reps: Vec<ImageSkiaRep>,
    /// The size of the first rep added, in DIP.
    size: Size,
}

impl PngImageSource {
    /// Decodes `png_rep` and stores it. `false` if it does not decode.
    fn add_png_data(&mut self, png_rep: &ImagePngRep) -> bool {
        let rep = image_skia_rep_from_png(png_rep);
        if rep.is_null() {
            return false;
        }
        if self.size.is_empty() {
            self.size = Size::new(rep.get_width(), rep.get_height());
        }
        let position = self
            .image_skia_reps
            .partition_point(|stored| stored.scale() < rep.scale());
        let same_scale_stored = self
            .image_skia_reps
            .get(position)
            .is_some_and(|stored| stored.scale() == rep.scale());
        if !same_scale_stored {
            self.image_skia_reps.insert(position, rep);
        }
        true
    }
}

impl ImageSkiaSource for PngImageSource {
    /// The rep for `scale` if there is one. Otherwise the smallest rep that is at
    /// least `scale`, or else the largest one. A null rep if there are none.
    fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
        let mut chosen: Option<&ImageSkiaRep> = None;
        for candidate in &self.image_skia_reps {
            if candidate.scale() == scale {
                return candidate.clone();
            }
            if chosen.is_none_or(|rep| rep.scale() < candidate.scale()) {
                chosen = Some(candidate);
            }
            if chosen.is_some_and(|rep| rep.scale() >= scale) {
                break;
            }
        }
        chosen.cloned().unwrap_or_default()
    }
}

/// The rep of one PNG. A null rep if the data is missing or does not decode.
fn image_skia_rep_from_png(png_rep: &ImagePngRep) -> ImageSkiaRep {
    let Some(data) = &png_rep.raw_data else {
        return ImageSkiaRep::default();
    };
    decode_png(data)
        .and_then(|bitmap| ImageSkiaRep::from_bitmap(bitmap, png_rep.scale))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_scale_factor::test::ScopedSetSupportedResourceScaleFactors;
    use crate::resource_scale_factor::ResourceScaleFactor::{K100Percent, K200Percent};
    use crate::services::{set_image_resizer, set_png_codec, ImageResizer};
    use third_party_api::skia::{color_set_argb, Color, ImageCodec, ImageInfo};

    /// `SK_ColorGREEN`, the default colour of the test bitmaps.
    const GREEN: Color = color_set_argb(0xff, 0x00, 0xff, 0x00);

    /// Makes blank bitmaps of the requested size. The tests check sizes only.
    struct BlankResizer;

    impl ImageResizer for BlankResizer {
        fn resize_lanczos3(&self, _bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap> {
            Bitmap::new(ImageInfo::n32_premul(width, height))
        }
    }

    /// The fixture of `ImageTest`: 1x and 2x are the supported scales.
    fn setup() -> ScopedSetSupportedResourceScaleFactors {
        set_image_resizer(Some(Rc::new(BlankResizer)));
        ScopedSetSupportedResourceScaleFactors::new(&[K100Percent, K200Percent])
    }

    /// `gt::CreateBitmap`: an N32 bitmap filled with `color`.
    fn create_bitmap(width: i32, height: i32, color: Color) -> Bitmap {
        let mut bitmap = Bitmap::new(ImageInfo::n32_premul(width, height)).unwrap();
        erase_n32(&mut bitmap, color);
        bitmap
    }

    /// `gt::CreateImageSkia`, with the default colour.
    fn create_image_skia(width: i32, height: i32) -> ImageSkia {
        ImageSkia::create_from_1x_bitmap(create_bitmap(width, height, GREEN)).unwrap()
    }

    /// `gt::ImageSkiaStructureMatches`.
    fn image_skia_structure_matches(
        image_skia: &ImageSkia,
        width: i32,
        height: i32,
        scales: &[f32],
    ) -> bool {
        if image_skia.is_null()
            || image_skia.width() != width
            || image_skia.height() != height
            || image_skia.image_reps().len() != scales.len()
        {
            return false;
        }
        for &scale in scales {
            let image_rep = image_skia.get_representation(scale);
            if image_rep.is_null() || image_rep.scale() != scale {
                return false;
            }
            // The C++ casts `width * scale` to int, which truncates.
            if image_rep.pixel_width() != (width as f32 * scale) as i32
                || image_rep.pixel_height() != (height as f32 * scale) as i32
            {
                return false;
            }
        }
        true
    }

    #[test]
    fn empty_image() {
        // Test the default constructor.
        let image = Image::default();
        assert_eq!(0, image.representation_count());
        assert!(image.is_empty());
        assert_eq!(0, image.width());
        assert_eq!(0, image.height());
    }

    // Test constructing a gfx::Image from an empty PlatformImage. The platform
    // image is not on Linux, so only the ImageSkia and PNG parts are ported.
    #[test]
    fn empty_image_from_empty_platform_image() {
        // gfx::ImageSkia and gfx::ImagePNGRep are available on all platforms.
        let image_skia = ImageSkia::default();
        assert!(image_skia.is_null());
        let image2 = Image::from_image_skia(image_skia);
        assert!(image2.is_empty());
        assert_eq!(0, image2.width());
        assert_eq!(0, image2.height());
        assert_eq!(0, image2.representation_count());

        let image_png_reps: Vec<ImagePngRep> = Vec::new();
        let image3 = Image::from_png_reps(&image_png_reps);
        assert!(image3.is_empty());
        assert_eq!(0, image3.width());
        assert_eq!(0, image3.height());
        assert_eq!(0, image3.representation_count());
    }

    // The resulting Image should be empty when it is created using obviously
    // invalid data.
    #[test]
    fn empty_image_from_obviously_invalid_png_image() {
        let image1 = Image::from_png_reps(&[ImagePngRep::new(None, 1.0)]);
        assert!(image1.is_empty());
        assert_eq!(0, image1.representation_count());

        let image2 = Image::from_png_reps(&[ImagePngRep::new(Some(empty_bytes()), 1.0)]);
        assert!(image2.is_empty());
        assert_eq!(0, image2.representation_count());
    }

    // Test the Width, Height and Size of an empty and non-empty image.
    #[test]
    fn image_size() {
        let _scale = setup();
        let image = Image::default();
        assert_eq!(0, image.width());
        assert_eq!(0, image.height());
        assert_eq!(Size::new(0, 0), image.size());

        let image2 = Image::from_image_skia(create_image_skia(10, 25));
        assert_eq!(10, image2.width());
        assert_eq!(25, image2.height());
        assert_eq!(Size::new(10, 25), image2.size());
    }

    #[test]
    fn skia_to_skia() {
        let _scale = setup();
        let image = Image::from_image_skia(create_image_skia(25, 25));
        assert_eq!(25, image.width());
        assert_eq!(25, image.height());

        // Test ToImageSkia().
        let image_skia1 = image.to_image_skia().unwrap();
        assert!(!image_skia1.is_null());
        assert_eq!(1, image.representation_count());

        // Make sure double conversion doesn't happen.
        let image_skia2 = image.to_image_skia().unwrap();
        assert_eq!(1, image.representation_count());

        // ToImageSkia() should always return the same gfx::ImageSkia.
        assert!(image_skia1.backed_by_same_object_as(&image_skia2));

        // Test ToSkBitmap().
        let bitmap1 = image.to_sk_bitmap().unwrap();
        let bitmap2 = image.to_sk_bitmap().unwrap();
        assert!(!bitmap1.is_null());
        assert!(Rc::ptr_eq(&bitmap1, &bitmap2));
        assert_eq!(1, image.representation_count());
        assert!(image.has_representation(RepresentationType::Skia));
    }

    #[test]
    fn empty_image_to_png() {
        let image = Image::default();
        assert!(image.as_1x_png_bytes().is_empty());
        assert!(image.to_image_skia().is_none());
    }

    // Check that getting the 1x PNG bytes from images which do not have a 1x
    // representation returns empty bytes.
    #[test]
    fn image_no_1x_to_png() {
        let _scale = setup();
        // Image with 2x only.
        let size_2x = 50;
        let mut image_skia = ImageSkia::default();
        image_skia.add_representation(
            ImageSkiaRep::from_bitmap(create_bitmap(size_2x, size_2x, GREEN), 2.0).unwrap(),
        );
        let image1 = Image::from_image_skia(image_skia);
        assert!(image1.as_1x_png_bytes().is_empty());

        // The C++ makes these bytes with the encoder. This test never decodes them,
        // so any bytes give the same result. There is no encoder here.
        let image_png_reps = [ImagePngRep::new(Some(Rc::from(&b"2x"[..])), 2.0)];
        let image2 = Image::from_png_reps(&image_png_reps);
        assert!(!image2.is_empty());
        assert_eq!(0, image2.width());
        assert_eq!(0, image2.height());
        assert!(image2.as_1x_png_bytes().is_empty());
    }

    /// A codec that rejects all data, as a decoder does for data that is not PNG.
    struct RejectingCodec;

    impl ImageCodec for RejectingCodec {
        fn decode(&self, _data: &[u8]) -> Option<Bitmap> {
            None
        }

        fn encode(&self, _bitmap: &Bitmap, _discard_transparency: bool) -> Option<Vec<u8>> {
            None
        }
    }

    /// `gt::CheckImageIndicatesPNGDecodeFailure`: a bitmap of at least 16x16 that is
    /// red at (10, 10).
    fn check_image_indicates_png_decode_failure(image: &Image) {
        let bitmap = image.as_bitmap();
        assert!(!bitmap.is_null());
        assert!(16 <= bitmap.width());
        assert!(16 <= bitmap.height());
        // BGRA, so red is the third byte.
        assert_eq!(Some(&[0, 0, 0xff, 0xff][..]), bitmap.pixel(10, 10));
    }

    #[test]
    fn png_decode_to_skia_failure() {
        let _scale = setup();
        let previous = set_png_codec(Some(Rc::new(RejectingCodec)));
        let invalid_bytes = *b"0";
        let image =
            Image::from_png_reps(&[ImagePngRep::new(Some(Rc::from(&invalid_bytes[..])), 1.0)]);
        check_image_indicates_png_decode_failure(&image);
        set_png_codec(previous);
    }

    #[test]
    fn copy() {
        let _scale = setup();
        // The Skia rep is the only one on this platform, so there is one rep.
        let image1 = Image::from_image_skia(create_image_skia(25, 25));
        assert_eq!(25, image1.width());
        assert_eq!(25, image1.height());

        let image2 = image1.clone();
        assert_eq!(25, image2.width());
        assert_eq!(25, image2.height());
        assert_eq!(1, image1.representation_count());
        assert_eq!(1, image2.representation_count());
        assert!(image1
            .to_image_skia()
            .unwrap()
            .backed_by_same_object_as(&image2.to_image_skia().unwrap()));
        assert_eq!(1, image2.representation_count());
        assert_eq!(1, image1.representation_count());
    }

    #[test]
    fn move_image() {
        let _scale = setup();
        let mut image1 = Image::from_image_skia(create_image_skia(25, 25));
        assert_eq!(25, image1.width());
        assert_eq!(25, image1.height());

        // A moved-from image is left empty, which `take` does here.
        let image2 = std::mem::take(&mut image1);
        assert_eq!(25, image2.width());
        assert_eq!(25, image2.height());
        assert_eq!(0, image1.representation_count());
        assert_eq!(1, image2.representation_count());
    }

    #[test]
    fn copy_preserves_backing_store() {
        let _scale = setup();
        let size_1x = Size::new(25, 25);
        let image = Image::from_image_skia(create_image_skia(size_1x.width(), size_1x.height()));
        // A new image from the bitmap of the first one.
        let image2 = Image::create_from_1x_bitmap(image.as_bitmap()).unwrap();
        let image_skia = image.as_image_skia();
        let image_skia2 = image2.as_image_skia();

        // Because we haven't copied the image representation (scale info, etc.) the
        // new Skia image isn't backed by the same object, but it should still contain
        // the same bitmap data. The C++ compares the pixel pointers, which this port
        // cannot, since a bitmap copy has its own pixels. It compares the pixels.
        assert!(!image_skia2.backed_by_same_object_as(&image_skia));
        assert_eq!(image_skia.bitmap().pixels(), image_skia2.bitmap().pixels());
    }

    #[test]
    fn multi_resolution_image_skia() {
        let _scale = setup();
        let width_1x = 10;
        let height_1x = 12;
        let width_2x = 20;
        let height_2x = 24;

        let mut image_skia = ImageSkia::default();
        image_skia.add_representation(
            ImageSkiaRep::from_bitmap(create_bitmap(width_1x, height_1x, GREEN), 1.0).unwrap(),
        );
        image_skia.add_representation(
            ImageSkiaRep::from_bitmap(create_bitmap(width_2x, height_2x, GREEN), 2.0).unwrap(),
        );

        let scales = [1.0, 2.0];
        assert!(image_skia_structure_matches(
            &image_skia,
            width_1x,
            height_1x,
            &scales
        ));

        // Check that the image has a single representation.
        let image = Image::from_image_skia(image_skia);
        assert_eq!(1, image.representation_count());
        assert_eq!(width_1x, image.width());
        assert_eq!(height_1x, image.height());
    }

    #[test]
    fn remove_from_multi_resolution_image_skia() {
        let _scale = setup();
        let width_2x = 20;
        let height_2x = 24;

        let mut image_skia = ImageSkia::default();
        image_skia.add_representation(
            ImageSkiaRep::from_bitmap(create_bitmap(width_2x, height_2x, GREEN), 2.0).unwrap(),
        );
        assert_eq!(1, image_skia.image_reps().len());
        image_skia.remove_representation(1.0);
        assert_eq!(1, image_skia.image_reps().len());
        image_skia.remove_representation(2.0);
        assert_eq!(0, image_skia.image_reps().len());
    }

    // Tests that gfx::Image does indeed take ownership of the SkBitmap it is
    // passed.
    #[test]
    fn ownership_test() {
        let _scale = setup();
        let image = {
            let bitmap = create_bitmap(10, 10, GREEN);
            assert!(!bitmap.is_null());
            Image::from_image_skia(ImageSkia::from_rep(
                ImageSkiaRep::from_bitmap(bitmap, 1.0).unwrap(),
            ))
        };
        assert!(!image.to_sk_bitmap().unwrap().is_null());
    }

    // An image made from no PNG reps is the error image, a 16x16 red one, as the
    // C++ GetErrorImageSkia returns.
    #[test]
    fn no_png_reps_give_the_error_image() {
        let _scale = setup();
        let image_skia = image_skia_from_png(&[]);
        assert_eq!(Size::new(16, 16), image_skia.size());
        assert!(image_skia.get_representation(1.0).get_bitmap().pixels()[2] == 0xff);
    }
}
