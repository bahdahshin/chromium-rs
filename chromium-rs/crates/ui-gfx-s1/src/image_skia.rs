// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image_skia.h`, and the methods of `image_skia.cc`, which is not
//! in this slice.
//!
//! An `ImageSkia` is one image, in DIP, with a representation for each scale. It
//! is cheap to clone: clones share the storage, as the C++ copies do. The storage
//! is an `Rc`, so an `ImageSkia` stays on the thread that made it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use third_party_api::skia::Bitmap;

use crate::geometry::Size;
use crate::image_skia_rep::{scale_image_skia_rep, ImageSkiaRep};
use crate::image_skia_source::ImageSkiaSource;
use crate::resource_scale_factor::{
    get_scale_for_resource_scale_factor, get_supported_resource_scale_factor_for_rescale,
    get_supported_resource_scale_factors,
};

/// The scale that `rescale` uses in place of `scale`: the scale of the supported
/// resource that is best to resample from. If there is none (the list was never
/// set), `scale` itself.
fn rescale_resource_scale(scale: f32) -> f32 {
    get_supported_resource_scale_factor_for_rescale(scale)
        .map_or(scale, get_scale_for_resource_scale_factor)
}

/// `ImageSkiaStorage`. Shared by all copies of an `ImageSkia`.
///
/// Each part has its own `RefCell`, and no borrow is held while the source runs,
/// so a source may look at the image it belongs to. The C++ sequence checks are
/// not needed: this type cannot leave its thread.
struct ImageSkiaStorage {
    /// One rep per scale. Null reps are kept too, as a cache of misses.
    image_reps: RefCell<Vec<ImageSkiaRep>>,
    /// Makes the reps that are not here yet. Taken out while it runs.
    source: RefCell<Option<Box<dyn ImageSkiaSource>>>,
    /// Size in DIP.
    size: Cell<Size>,
    read_only: Cell<bool>,
    /// Counts the calls to `delete_source`. A source that is deleted while it runs
    /// is not put back.
    source_deletions: Cell<u32>,
}

impl ImageSkiaStorage {
    fn new(source: Option<Box<dyn ImageSkiaSource>>, size: Size) -> Self {
        Self {
            image_reps: RefCell::new(Vec::new()),
            source: RefCell::new(source),
            size: Cell::new(size),
            read_only: Cell::new(false),
            source_deletions: Cell::new(0),
        }
    }

    fn has_source(&self) -> bool {
        self.source.borrow().is_some()
    }

    fn delete_source(&self) {
        *self.source.borrow_mut() = None;
        self.source_deletions
            .set(self.source_deletions.get().wrapping_add(1));
    }

    fn can_modify(&self) -> bool {
        !self.read_only.get()
    }

    fn has_representation_at_all_scales(&self) -> bool {
        self.source
            .borrow()
            .as_ref()
            .is_some_and(|source| source.has_representation_at_all_scales())
    }

    /// Asks the source for `scale`. `None` if there is no source.
    ///
    /// The source is taken out while it runs. If it deletes the source meanwhile,
    /// the deletion stands. Otherwise it is put back.
    fn fetch_from_source(&self, scale: f32) -> Option<ImageSkiaRep> {
        let mut source = self.source.borrow_mut().take()?;
        let deletions_before = self.source_deletions.get();
        let rep = source.get_image_for_scale(scale);
        if self.source_deletions.get() == deletions_before {
            *self.source.borrow_mut() = Some(source);
        }
        Some(rep)
    }

    /// `ImageSkiaStorage::AddRepresentation`.
    fn add_representation(&self, image: ImageSkiaRep) {
        if image.scale() != 1.0 {
            // An unscaled rep becomes a 1x one, so the image counts as scaled.
            let mut reps = self.image_reps.borrow_mut();
            if let Some(slot) = reps.iter_mut().find(|rep| rep.unscaled()) {
                *slot = slot.with_scale_one();
            }
        }
        self.image_reps.borrow_mut().push(image);
    }

    /// `ImageSkiaStorage::FindRepresentation`. Returns the index of the rep whose
    /// scale best matches `scale`, and fetches a new one from the source when
    /// `fetch_new_image` is set. `allow_rescale` false returns the supported rep
    /// itself when the source does not have every scale.
    fn find_representation(
        &self,
        scale: f32,
        mut fetch_new_image: bool,
        allow_rescale: bool,
    ) -> Option<usize> {
        if !allow_rescale && self.has_source() && !self.has_representation_at_all_scales() {
            let resource_scale = rescale_resource_scale(scale);
            return self.find_representation(resource_scale, fetch_new_image, true);
        }

        let mut exact = None;
        let mut closest_downscale = None;
        let mut closest_upscale = None;
        let mut smallest_downscale_diff = f32::MAX;
        let mut smallest_upscale_diff = f32::MAX;
        {
            let reps = self.image_reps.borrow();
            for (index, rep) in reps.iter().enumerate() {
                if rep.scale() == scale {
                    // An exact match ends the search. A null one only stops the fetch.
                    fetch_new_image = false;
                    if rep.is_null() {
                        continue;
                    }
                    exact = Some(index);
                    break;
                }
                if rep.is_null() {
                    continue;
                }
                if rep.scale() > scale {
                    let diff = rep.scale() - scale;
                    if diff < smallest_downscale_diff {
                        closest_downscale = Some(index);
                        smallest_downscale_diff = diff;
                    }
                } else {
                    let diff = scale - rep.scale();
                    if diff < smallest_upscale_diff {
                        closest_upscale = Some(index);
                        smallest_upscale_diff = diff;
                    }
                }
            }
        }

        if fetch_new_image && self.has_source() {
            let resource_scale = if self.has_representation_at_all_scales() {
                scale
            } else {
                rescale_resource_scale(scale)
            };
            let image = if scale != resource_scale {
                // Resample from the supported scale, which fetches it if needed.
                let index = self.find_representation(resource_scale, fetch_new_image, true)?;
                let base = self.image_reps.borrow().get(index).cloned()?;
                if base.unscaled() {
                    base
                } else {
                    scale_image_skia_rep(&base, scale)
                }
            } else {
                let mut image = self.fetch_from_source(scale).unwrap_or_default();
                // The source may not have this scale. Then take 1x and resample it.
                if image.is_null() && scale != 1.0 {
                    let base = self.fetch_from_source(1.0).unwrap_or_default();
                    image = scale_image_skia_rep(&base, scale);
                }
                image
            };

            // Store the new rep, unless one with the same scale is already there.
            let already_stored = self
                .image_reps
                .borrow()
                .iter()
                .any(|rep| rep.scale() == image.scale());
            let next_scale = if image.is_null() {
                scale
            } else {
                image.scale()
            };
            if !image.is_null() && !already_stored {
                self.image_reps.borrow_mut().push(image);
            }
            // The new rep is now an exact match, or else the closest one is used.
            return self.find_representation(next_scale, false, true);
        }

        exact.or(closest_downscale).or(closest_upscale)
    }
}

/// An image with a representation for each scale. A null `ImageSkia` has no
/// storage.
#[derive(Clone, Default)]
pub struct ImageSkia {
    storage: Option<Rc<ImageSkiaStorage>>,
}

impl ImageSkia {
    /// `ImageSkia(source, size)`: an image of `size` in DIP whose reps come from
    /// `source`.
    pub fn with_source_size(source: Box<dyn ImageSkiaSource>, size: Size) -> Self {
        Self {
            storage: Some(Rc::new(ImageSkiaStorage::new(Some(source), size))),
        }
    }

    /// `ImageSkia(source, scale)`: an image whose size is the size of the rep that
    /// `source` gives for `scale`. A null `ImageSkia` if it gives none.
    pub fn with_source_scale(source: Box<dyn ImageSkiaSource>, scale: f32) -> Self {
        let storage = ImageSkiaStorage::new(Some(source), Size::default());
        let found = storage
            .find_representation(scale, true, true)
            .and_then(|index| storage.image_reps.borrow().get(index).cloned());
        match found {
            Some(rep) if !rep.is_null() => {
                storage
                    .size
                    .set(Size::new(rep.get_width(), rep.get_height()));
            }
            _ => storage.delete_source(),
        }
        if storage.has_source() {
            Self {
                storage: Some(Rc::new(storage)),
            }
        } else {
            Self::default()
        }
    }

    /// `ImageSkia(const ImageSkiaRep&)`: an image with the single rep `image_rep`.
    /// The caller passes a non-null rep, as the C++ DCHECKs.
    pub fn from_rep(image_rep: ImageSkiaRep) -> Self {
        let mut image = Self::default();
        image.init(image_rep);
        image
    }

    /// `ImageSkia::CreateFromBitmap`. A bitmap that draws nothing gives a null
    /// image. `None` if the bitmap is not N32, which the C++ CHECKs.
    pub fn create_from_bitmap(bitmap: Bitmap, scale: f32) -> Option<Self> {
        if bitmap.draws_nothing() {
            return Some(Self::default());
        }
        ImageSkiaRep::from_bitmap(bitmap, scale).map(Self::from_rep)
    }

    /// `ImageSkia::CreateFrom1xBitmap`. The bitmap is unscaled. See
    /// [`create_from_bitmap`](Self::create_from_bitmap).
    pub fn create_from_1x_bitmap(bitmap: Bitmap) -> Option<Self> {
        if bitmap.draws_nothing() {
            return Some(Self::default());
        }
        ImageSkiaRep::from_bitmap(bitmap, 0.0).map(Self::from_rep)
    }

    /// A copy with its own storage and the reps this image has now. It does not
    /// call the source, so call `ensure_reps_for_supported_scales` first to get
    /// those.
    pub fn deep_copy(&self) -> Self {
        let mut copy = Self::default();
        if self.is_null() {
            return copy;
        }
        for rep in self.image_reps_including_null() {
            copy.add_representation(rep);
        }
        copy
    }

    /// True if both share the same storage. Two null images are the same.
    pub fn backed_by_same_object_as(&self, other: &ImageSkia) -> bool {
        match (&self.storage, &other.storage) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// The address of the storage, or null for a null image. Two images give the
    /// same address exactly when they are backed by the same object.
    pub fn get_backing_object(&self) -> *const () {
        self.storage
            .as_ref()
            .map_or(std::ptr::null(), |storage| Rc::as_ptr(storage).cast())
    }

    /// Adds `image_rep` to the reps. A null image takes it as its first rep.
    /// Returns `false` and changes nothing if the image is read-only.
    pub fn add_representation(&mut self, image_rep: ImageSkiaRep) -> bool {
        match &self.storage {
            None => self.init(image_rep),
            Some(storage) => {
                if !storage.can_modify() {
                    return false;
                }
                storage.add_representation(image_rep);
            }
        }
        true
    }

    /// Removes the rep at `scale`, if there is one. Does nothing for a null image
    /// or a read-only one.
    pub fn remove_representation(&mut self, scale: f32) {
        let Some(storage) = &self.storage else {
            return;
        };
        if !storage.can_modify() {
            return;
        }
        let Some(index) = storage.find_representation(scale, false, true) else {
            return;
        };
        let matches = storage
            .image_reps
            .borrow()
            .get(index)
            .is_some_and(|rep| rep.scale() == scale);
        if matches {
            storage.image_reps.borrow_mut().remove(index);
        }
    }

    /// True if there is a rep at exactly `scale`. A source that has every scale
    /// always has one.
    pub fn has_representation(&self, scale: f32) -> bool {
        let Some(storage) = &self.storage else {
            return false;
        };
        if storage.has_representation_at_all_scales() {
            return true;
        }
        storage
            .find_representation(scale, false, true)
            .and_then(|index| {
                storage
                    .image_reps
                    .borrow()
                    .get(index)
                    .map(|rep| rep.scale())
            })
            .is_some_and(|rep_scale| rep_scale == scale)
    }

    /// The rep for `scale`: an exact one, or the closest, or one made from another
    /// scale. A null rep if there is none.
    pub fn get_representation(&self, scale: f32) -> ImageSkiaRep {
        let Some(storage) = &self.storage else {
            return ImageSkiaRep::default();
        };
        storage
            .find_representation(scale, true, true)
            .and_then(|index| storage.image_reps.borrow().get(index).cloned())
            .unwrap_or_default()
    }

    /// Like `get_representation`, but if the source does not have every scale, it
    /// returns the supported rep itself instead of resampling it to `scale`.
    pub fn get_representation_without_rescale(&self, scale: f32) -> ImageSkiaRep {
        let Some(storage) = &self.storage else {
            return ImageSkiaRep::default();
        };
        storage
            .find_representation(scale, true, false)
            .and_then(|index| storage.image_reps.borrow().get(index).cloned())
            .unwrap_or_default()
    }

    /// Makes the image read-only. Its reps can still be fetched. Does nothing for
    /// a null image.
    pub fn set_read_only(&mut self) {
        if let Some(storage) = &self.storage {
            storage.read_only.set(true);
        }
    }

    /// Makes the image safe to share between threads: it gets every supported rep,
    /// loses its source, and becomes read-only. Does nothing for a null image.
    pub fn make_thread_safe(&mut self) {
        if self.storage.is_none() {
            return;
        }
        self.ensure_reps_for_supported_scales();
        if let Some(storage) = &self.storage {
            storage.delete_source();
            storage.read_only.set(true);
        }
    }

    /// True if the image is read-only and has no source. A null image is.
    pub fn is_thread_safe(&self) -> bool {
        self.storage
            .as_ref()
            .is_none_or(|storage| storage.read_only.get() && !storage.has_source())
    }

    /// True for an image that has no storage.
    pub fn is_null(&self) -> bool {
        self.storage.is_none()
    }

    /// Width in DIP, or 0 for a null image.
    pub fn width(&self) -> i32 {
        self.size().width()
    }

    /// Height in DIP, or 0 for a null image.
    pub fn height(&self) -> i32 {
        self.size().height()
    }

    /// Size in DIP, or 0 by 0 for a null image.
    pub fn size(&self) -> Size {
        self.storage
            .as_ref()
            .map_or_else(Size::default, |storage| storage.size.get())
    }

    /// The pixels of the 1x rep, or of the rep closest to 1x. A null bitmap for a
    /// null image or if there is no rep.
    pub fn bitmap(&self) -> Rc<Bitmap> {
        let Some(storage) = &self.storage else {
            return Rc::default();
        };
        storage
            .find_representation(1.0, true, true)
            .and_then(|index| {
                storage
                    .image_reps
                    .borrow()
                    .get(index)
                    .map(ImageSkiaRep::shared_bitmap)
            })
            .unwrap_or_default()
    }

    /// The reps, without the null ones kept as cache.
    pub fn image_reps(&self) -> Vec<ImageSkiaRep> {
        self.image_reps_including_null()
            .into_iter()
            .filter(|rep| !rep.is_null())
            .collect()
    }

    /// Asks the source for a rep at each supported scale, so that they are all
    /// here. Does nothing without a source.
    pub fn ensure_reps_for_supported_scales(&self) {
        let Some(storage) = &self.storage else {
            return;
        };
        if !storage.has_source() {
            return;
        }
        let supported = get_supported_resource_scale_factors().unwrap_or_default();
        for scale_factor in supported {
            let scale = get_scale_for_resource_scale_factor(scale_factor);
            storage.find_representation(scale, true, true);
        }
    }

    /// Removes the reps that would be resampled to `scale` from some other
    /// supported scale. Those are only a cache.
    pub fn remove_unsupported_representations_for_scale(&mut self, scale: f32) {
        for rep in self.image_reps() {
            let test_scale = rep.scale();
            if test_scale != scale && rescale_resource_scale(test_scale) == scale {
                self.remove_representation(test_scale);
            }
        }
    }

    /// True if this is the only image that holds the storage. A null image is not.
    pub fn is_uniquely_owned(&self) -> bool {
        self.storage
            .as_ref()
            .is_some_and(|storage| Rc::strong_count(storage) == 1)
    }

    /// `Init`: makes the storage hold only `image_rep`.
    fn init(&mut self, image_rep: ImageSkiaRep) {
        let size = Size::new(image_rep.get_width(), image_rep.get_height());
        let storage = ImageSkiaStorage::new(None, size);
        storage.image_reps.borrow_mut().push(image_rep);
        self.storage = Some(Rc::new(storage));
    }

    /// `ImageSkiaStorage::image_reps` with the null ones.
    fn image_reps_including_null(&self) -> Vec<ImageSkiaRep> {
        self.storage
            .as_ref()
            .map_or_else(Vec::new, |storage| storage.image_reps.borrow().clone())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::image_skia_source::ImageSkiaSource;
    use crate::resource_scale_factor::test::ScopedSetSupportedResourceScaleFactors;
    use crate::resource_scale_factor::ResourceScaleFactor;
    use crate::resource_scale_factor::ResourceScaleFactor::{K100Percent, K200Percent};
    use crate::services::{set_image_resizer, ImageResizer};
    use third_party_api::skia::ImageInfo;

    /// Makes blank bitmaps of the requested size. The tests check sizes only, so
    /// the pixels are not used.
    struct BlankResizer;

    impl ImageResizer for BlankResizer {
        fn resize_lanczos3(&self, _bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap> {
            Bitmap::new(ImageInfo::n32_premul(width, height))
        }
    }

    /// The setup of `ImageSkiaTest`: 1x and 2x are the supported scales. The
    /// returned guard restores the scales when it is dropped.
    fn setup() -> ScopedSetSupportedResourceScaleFactors {
        set_image_resizer(Some(Rc::new(BlankResizer)));
        ScopedSetSupportedResourceScaleFactors::new(&[K100Percent, K200Percent])
    }

    struct FixedSource(ImageSkiaRep);

    impl ImageSkiaSource for FixedSource {
        fn get_image_for_scale(&mut self, _scale: f32) -> ImageSkiaRep {
            self.0.clone()
        }
    }

    struct FixedScaleSource(ImageSkiaRep);

    impl ImageSkiaSource for FixedScaleSource {
        fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
            if !self.0.unscaled() && self.0.scale() != scale {
                return ImageSkiaRep::default();
            }
            self.0.clone()
        }
    }

    /// Makes a rep of `size` at any scale. The test keeps `last_requested` to see
    /// what was asked for. The C++ keeps a pointer to the source instead.
    struct DynamicSource {
        size: Size,
        last_requested: Rc<Cell<f32>>,
    }

    impl DynamicSource {
        fn new(size: Size) -> (Self, Rc<Cell<f32>>) {
            let last_requested = Rc::new(Cell::new(0.0));
            let source = Self {
                size,
                last_requested: Rc::clone(&last_requested),
            };
            (source, last_requested)
        }
    }

    impl ImageSkiaSource for DynamicSource {
        fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
            self.last_requested.set(scale);
            ImageSkiaRep::placeholder(self.size, scale)
        }
    }

    /// `GetLastRequestedScaleAndReset`.
    fn last_requested_scale_and_reset(last_requested: &Cell<f32>) -> f32 {
        let result = last_requested.get();
        last_requested.set(0.0);
        result
    }

    struct NullSource;

    impl ImageSkiaSource for NullSource {
        fn get_image_for_scale(&mut self, _scale: f32) -> ImageSkiaRep {
            ImageSkiaRep::default()
        }
    }

    /// `DynamicSource`, with a representation at every scale.
    struct AllScalesSource(DynamicSource);

    impl ImageSkiaSource for AllScalesSource {
        fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
            self.0.get_image_for_scale(scale)
        }

        fn has_representation_at_all_scales(&self) -> bool {
            true
        }
    }

    fn sorted_scale_factors(image: &ImageSkia) -> Vec<f32> {
        let mut scale_factors: Vec<f32> =
            image.image_reps().iter().map(|rep| rep.scale()).collect();
        scale_factors.sort_by(f32::total_cmp);
        scale_factors
    }

    fn placeholder(width: i32, height: i32, scale: f32) -> ImageSkiaRep {
        ImageSkiaRep::placeholder(Size::new(width, height), scale)
    }

    #[test]
    fn fixed_source() {
        let _scale = setup();
        let image = placeholder(100, 200, 0.0);
        let image_skia =
            ImageSkia::with_source_size(Box::new(FixedSource(image)), Size::new(100, 200));
        assert_eq!(0, image_skia.image_reps().len());

        let result_100p = image_skia.get_representation(1.0);
        assert_eq!(100, result_100p.get_width());
        assert_eq!(200, result_100p.get_height());
        assert_eq!(1.0, result_100p.scale());
        assert_eq!(1, image_skia.image_reps().len());

        let result_200p = image_skia.get_representation(2.0);
        assert_eq!(100, result_200p.get_width());
        assert_eq!(200, result_200p.get_height());
        assert_eq!(100, result_200p.pixel_width());
        assert_eq!(200, result_200p.pixel_height());
        assert_eq!(1.0, result_200p.scale());
        assert_eq!(1, image_skia.image_reps().len());

        let result_300p = image_skia.get_representation(3.0);
        assert_eq!(100, result_300p.get_width());
        assert_eq!(200, result_300p.get_height());
        assert_eq!(100, result_300p.pixel_width());
        assert_eq!(200, result_300p.pixel_height());
        assert_eq!(1.0, result_300p.scale());
        assert_eq!(1, image_skia.image_reps().len());

        // Get the representation again and make sure it doesn't
        // generate new image skia rep.
        image_skia.get_representation(1.0);
        image_skia.get_representation(2.0);
        image_skia.get_representation(3.0);
        assert_eq!(1, image_skia.image_reps().len());
    }

    #[test]
    fn fixed_scaled_source() {
        let _scale = setup();
        let image = placeholder(100, 200, 1.0);
        let image_skia =
            ImageSkia::with_source_size(Box::new(FixedScaleSource(image)), Size::new(100, 200));
        assert_eq!(0, image_skia.image_reps().len());

        let result_100p = image_skia.get_representation(1.0);
        assert_eq!(100, result_100p.get_width());
        assert_eq!(200, result_100p.get_height());
        assert_eq!(1.0, result_100p.scale());
        assert_eq!(1, image_skia.image_reps().len());

        // 2.0f data doesn't exist, then it falls back to 1.0f and rescale it.
        let result_200p = image_skia.get_representation(2.0);
        assert_eq!(100, result_200p.get_width());
        assert_eq!(200, result_200p.get_height());
        assert_eq!(200, result_200p.pixel_width());
        assert_eq!(400, result_200p.pixel_height());
        assert_eq!(2.0, result_200p.scale());
        assert_eq!(2, image_skia.image_reps().len());

        // Get the representation again and make sure it doesn't
        // generate new image skia rep.
        image_skia.get_representation(1.0);
        image_skia.get_representation(2.0);
        assert_eq!(2, image_skia.image_reps().len());
    }

    #[test]
    fn fixed_unscaled_source() {
        let _scale = setup();
        let image = placeholder(100, 200, 0.0);
        let image_skia =
            ImageSkia::with_source_size(Box::new(FixedScaleSource(image)), Size::new(100, 200));
        assert_eq!(0, image_skia.image_reps().len());

        let result_100p = image_skia.get_representation(1.0);
        assert_eq!(100, result_100p.pixel_width());
        assert_eq!(200, result_100p.pixel_height());
        assert!(result_100p.unscaled());
        assert_eq!(1, image_skia.image_reps().len());

        // 2.0f data doesn't exist, but unscaled ImageSkiaRep shouldn't be rescaled.
        let result_200p = image_skia.get_representation(2.0);
        assert_eq!(100, result_200p.pixel_width());
        assert_eq!(200, result_200p.pixel_height());
        assert!(result_200p.unscaled());
        assert_eq!(1, image_skia.image_reps().len());

        // Get the representation again and make sure it doesn't
        // generate new image skia rep.
        image_skia.get_representation(1.0);
        image_skia.get_representation(2.0);
        assert_eq!(1, image_skia.image_reps().len());
    }

    #[test]
    fn dynamic_source() {
        let _scale = setup();
        let (source, _last) = DynamicSource::new(Size::new(100, 200));
        let image_skia = ImageSkia::with_source_size(Box::new(source), Size::new(100, 200));
        assert_eq!(0, image_skia.image_reps().len());

        let result_100p = image_skia.get_representation(1.0);
        assert_eq!(100, result_100p.get_width());
        assert_eq!(200, result_100p.get_height());
        assert_eq!(1.0, result_100p.scale());
        assert_eq!(1, image_skia.image_reps().len());

        let result_200p = image_skia.get_representation(2.0);
        assert_eq!(100, result_200p.get_width());
        assert_eq!(200, result_200p.get_height());
        assert_eq!(200, result_200p.pixel_width());
        assert_eq!(400, result_200p.pixel_height());
        assert_eq!(2.0, result_200p.scale());
        assert_eq!(2, image_skia.image_reps().len());

        // Get the representation again and make sure it doesn't
        // generate new image skia rep.
        image_skia.get_representation(1.0);
        assert_eq!(2, image_skia.image_reps().len());
        image_skia.get_representation(2.0);
        assert_eq!(2, image_skia.image_reps().len());
    }

    // Tests that image_reps returns all of the representations in the
    // image when there are multiple representations for a scale factor.
    // This currently is the case with ImageLoader::LoadImages.
    #[test]
    fn many_reps_per_scale_factor() {
        let _scale = setup();
        let small_icon_1x = 16;
        let small_icon_2x = 32;
        let large_icon_1x = 32;
        let mut image = ImageSkia::with_source_size(
            Box::new(NullSource),
            Size::new(small_icon_1x, small_icon_1x),
        );

        // Simulate a source which loads images on a delay. Upon
        // GetImageForScaleFactor, it immediately returns null and starts loading
        // image reps slowly.
        image.get_representation(1.0);
        image.get_representation(2.0);

        // After a lengthy amount of simulated time, finally loaded image reps.
        image.add_representation(placeholder(small_icon_1x, small_icon_1x, 1.0));
        image.add_representation(placeholder(small_icon_2x, small_icon_2x, 2.0));
        image.add_representation(placeholder(large_icon_1x, large_icon_1x, 1.0));

        let image_reps = image.image_reps();
        assert_eq!(3, image_reps.len());
        let mut num_1x = 0;
        let mut num_2x = 0;
        for image_rep in &image_reps {
            if image_rep.scale() == 1.0 {
                num_1x += 1;
            } else if image_rep.scale() == 2.0 {
                num_2x += 1;
            }
        }
        assert_eq!(2, num_1x);
        assert_eq!(1, num_2x);
    }

    #[test]
    fn get_bitmap() {
        let _scale = setup();
        let (source, _last) = DynamicSource::new(Size::new(100, 200));
        let image_skia = ImageSkia::with_source_size(Box::new(source), Size::new(100, 200));
        let bitmap = image_skia.bitmap();
        assert!(!bitmap.is_null());
    }

    #[test]
    fn get_bitmap_from_empty() {
        let _scale = setup();
        // Create an image with 1 representation and remove it so the ImageSkiaStorage
        // is left with no representations.
        let mut empty_image = ImageSkia::from_rep(placeholder(100, 200, 1.0));
        let empty_image_copy = empty_image.clone();
        empty_image.remove_representation(1.0);

        // Check that ImageSkia::bitmap() still returns a valid SkBitmap pointer for
        // the image and all its copies.
        let bitmap = empty_image_copy.bitmap();
        assert!(bitmap.is_null());
        assert!(bitmap.info().is_empty());
    }

    #[test]
    fn backed_by_same_object_as() {
        let _scale = setup();
        // Null images should all be backed by the same object (NULL).
        let mut image = ImageSkia::default();
        let mut unrelated = ImageSkia::default();
        assert!(image.backed_by_same_object_as(&unrelated));

        image.add_representation(placeholder(10, 10, 1.0));
        let mut copy = image.clone();
        copy.add_representation(placeholder(10, 10, 2.0));
        unrelated.add_representation(placeholder(10, 10, 1.0));

        assert!(image.backed_by_same_object_as(&copy));
        assert!(!image.backed_by_same_object_as(&unrelated));
        assert!(!copy.backed_by_same_object_as(&unrelated));
    }

    #[test]
    fn unscaled() {
        let _scale = setup();
        // An ImageSkia created with 1x bitmap is unscaled.
        let mut image_skia = ImageSkia::create_from_1x_bitmap(Bitmap::default()).unwrap();
        assert!(image_skia.get_representation(1.0).unscaled());

        let rep_2x = placeholder(100, 100, 2.0);
        // When reps for other scales are added, the unscaled image
        // becomes scaled.
        image_skia.add_representation(rep_2x);
        assert!(!image_skia.get_representation(1.0).unscaled());
        assert!(!image_skia.get_representation(2.0).unscaled());
    }

    #[test]
    fn arbitrary_scale_factor() {
        let _scale = setup();
        // source is owned by |image|
        let (source, last_requested) = DynamicSource::new(Size::new(100, 200));
        let image = ImageSkia::with_source_size(Box::new(source), Size::new(100, 200));

        image.get_representation(1.5);
        assert_eq!(2.0, last_requested_scale_and_reset(&last_requested));
        let mut image_reps = image.image_reps();
        assert_eq!(2, image_reps.len());
        let mut scale_factors = sorted_scale_factors(&image);
        assert_eq!(1.5, scale_factors[0]);
        assert_eq!(2.0, scale_factors[1]);

        // Requesting 1.75 scale factor also falls back to 2.0f and rescale.
        // However, the image already has the 2.0f data, so it won't fetch again.
        image.get_representation(1.75);
        assert_eq!(0.0, last_requested_scale_and_reset(&last_requested));
        image_reps = image.image_reps();
        assert_eq!(3, image_reps.len());
        scale_factors = sorted_scale_factors(&image);
        assert_eq!(1.5, scale_factors[0]);
        assert_eq!(1.75, scale_factors[1]);
        assert_eq!(2.0, scale_factors[2]);

        // Requesting 1.25 scale factor also falls back to 2.0f and rescale.
        // However, the image already has the 2.0f data, so it won't fetch again.
        image.get_representation(1.25);
        assert_eq!(0.0, last_requested_scale_and_reset(&last_requested));
        image_reps = image.image_reps();
        assert_eq!(4, image_reps.len());
        scale_factors = sorted_scale_factors(&image);
        assert_eq!(1.25, scale_factors[0]);
        assert_eq!(1.5, scale_factors[1]);
        assert_eq!(1.75, scale_factors[2]);
        assert_eq!(2.0, scale_factors[3]);

        // 1.20 is falled back to 1.0.
        image.get_representation(1.20);
        assert_eq!(1.0, last_requested_scale_and_reset(&last_requested));
        image_reps = image.image_reps();
        assert_eq!(6, image_reps.len());
        scale_factors = sorted_scale_factors(&image);
        assert_eq!(1.0, scale_factors[0]);
        assert_eq!(1.2, scale_factors[1]);
        assert_eq!(1.25, scale_factors[2]);
        assert_eq!(1.5, scale_factors[3]);
        assert_eq!(1.75, scale_factors[4]);
        assert_eq!(2.0, scale_factors[5]);

        // Scale factor less than 1.0f will be falled back to 1.0f
        image.get_representation(0.75);
        assert_eq!(0.0, last_requested_scale_and_reset(&last_requested));
        image_reps = image.image_reps();
        assert_eq!(7, image_reps.len());
        scale_factors = sorted_scale_factors(&image);
        assert_eq!(0.75, scale_factors[0]);
        assert_eq!(1.0, scale_factors[1]);
        assert_eq!(1.2, scale_factors[2]);
        assert_eq!(1.25, scale_factors[3]);
        assert_eq!(1.5, scale_factors[4]);
        assert_eq!(1.75, scale_factors[5]);
        assert_eq!(2.0, scale_factors[6]);

        // Scale factor greater than 2.0f is falled back to 2.0f because it's not
        // supported.
        image.get_representation(3.0);
        assert_eq!(0.0, last_requested_scale_and_reset(&last_requested));
        image_reps = image.image_reps();
        assert_eq!(8, image_reps.len());
    }

    #[test]
    fn arbitrary_scale_factor_with_missing_resource() {
        let _scale = setup();
        let image = ImageSkia::with_source_size(
            Box::new(FixedScaleSource(placeholder(100, 200, 1.0))),
            Size::new(100, 200),
        );

        // Requesting 1.5f -- falls back to 2.0f, but couldn't find. It should
        // look up 1.0f and then rescale it. Note that the rescaled ImageSkiaRep will
        // have 2.0f scale.
        let rep = image.get_representation(1.5);
        assert_eq!(1.5, rep.scale());
        assert_eq!(2, image.image_reps().len());
        assert_eq!(2.0, image.image_reps()[0].scale());
        assert_eq!(1.5, image.image_reps()[1].scale());
    }

    #[test]
    fn unscaled_image_for_arbitrary_scale_factor() {
        let _scale = setup();
        // 0.0f means unscaled.
        let image = ImageSkia::with_source_size(
            Box::new(FixedScaleSource(placeholder(100, 200, 0.0))),
            Size::new(100, 200),
        );

        // Requesting 2.0f, which should return 1.0f unscaled image.
        let rep = image.get_representation(2.0);
        assert_eq!(1.0, rep.scale());
        assert_eq!("100x200", rep.pixel_size().to_string());
        assert!(rep.unscaled());
        assert_eq!(1, image.image_reps().len());

        // Same for any other scale factors.
        let rep15 = image.get_representation(1.5);
        assert_eq!(1.0, rep15.scale());
        assert_eq!("100x200", rep15.pixel_size().to_string());
        assert!(rep15.unscaled());
        assert_eq!(1, image.image_reps().len());

        let rep12 = image.get_representation(1.2);
        assert_eq!(1.0, rep12.scale());
        assert_eq!("100x200", rep12.pixel_size().to_string());
        assert!(rep12.unscaled());
        assert_eq!(1, image.image_reps().len());
    }

    // Tests that searching for representation uses supported scale values and that
    // scale values (floats) are not mismatched with scale factors (enums).
    #[test]
    fn supported_scale_value() {
        let _scale = setup();
        // ui::kScaleFactorNone isn't probably a good choice but we need a scale
        // factor with the enum value different from its corresponding scale value.
        // The only enum value which meets this requirement is kScaleFactorNone (enum
        // value 0 and scale value 1.0f). Enum values for other scale factors are
        // equal to scale values (for instance enum value for k200Percent is 2 and its
        // scale value is 2.0f).
        let _supported = ScopedSetSupportedResourceScaleFactors::new(&[
            ResourceScaleFactor::K200Percent,
            ResourceScaleFactor::K300Percent,
            ResourceScaleFactor::ScaleFactorNone,
        ]);
        let (source, last_requested) = DynamicSource::new(Size::new(100, 200));
        let image = ImageSkia::with_source_size(Box::new(source), Size::new(100, 200));

        image.get_representation(2.0);
        assert_eq!(2.0, last_requested_scale_and_reset(&last_requested));

        image.get_representation(3.0);
        assert_eq!(3.0, last_requested_scale_and_reset(&last_requested));

        // We request 1.0 scale but k100Percent is not currently supported. However,
        // kScaleFactorNone also uses 1.0 scale value. 1.0 is a valid scale then, and
        // we expect that source is asked for this scale. This test case also verifies
        // the fix for regression introduced in the past, where scale factor enum was
        // used in place of scale value.
        image.get_representation(1.0);
        assert_eq!(1.0, last_requested_scale_and_reset(&last_requested));
    }

    #[test]
    fn get_representation_without_rescale() {
        let _scale = setup();
        // Null image returns null rep.
        let null_image = ImageSkia::default();
        assert!(null_image
            .get_representation_without_rescale(1.75)
            .is_null());

        // Discrete-scale source returns the underlying supported resource scale
        // without CPU-rescaling, even if a rescaled rep was previously cached.
        let (discrete_source, discrete_last) = DynamicSource::new(Size::new(16, 16));
        let discrete_image =
            ImageSkia::with_source_size(Box::new(discrete_source), Size::new(16, 16));
        let unrescaled = discrete_image.get_representation_without_rescale(1.75023);
        assert_eq!(2.0, last_requested_scale_and_reset(&discrete_last));
        assert_eq!(2.0, unrescaled.scale());
        assert_eq!(Size::new(32, 32), unrescaled.pixel_size());
        assert_eq!(1, discrete_image.image_reps().len());

        // Triggering GetRepresentation(1.75023f) caches a 29x29 CPU-rescaled rep,
        // but GetRepresentationWithoutRescale(1.75023f) still returns the 2.0f rep.
        let rescaled = discrete_image.get_representation(1.75023);
        assert_eq!(1.75023, rescaled.scale());
        assert_eq!(Size::new(29, 29), rescaled.pixel_size());
        let unrescaled_after_cache = discrete_image.get_representation_without_rescale(1.75023);
        assert_eq!(2.0, unrescaled_after_cache.scale());
        assert_eq!(Size::new(32, 32), unrescaled_after_cache.pixel_size());

        // Source with representations at all scales returns the exact requested
        // scale.
        let (all_scales_source, _all_last) = DynamicSource::new(Size::new(16, 16));
        let vector_image = ImageSkia::with_source_size(
            Box::new(AllScalesSource(all_scales_source)),
            Size::new(16, 16),
        );
        let vector_rep = vector_image.get_representation_without_rescale(1.75023);
        assert_eq!(1.75023, vector_rep.scale());
    }

    // The tests below need the C++ DCHECKs for sequence checks (EmptyOnThreadTest,
    // StaticOnThreadTest, SourceOnThreadTest), so they are not ported.

    #[test]
    fn unscaled_null_rep_is_unscaled() {
        // The null rep of a null image is unscaled and has no pixels.
        let rep = ImageSkia::default().get_representation(1.0);
        assert!(rep.unscaled());
        assert!(rep.is_null());
        assert_eq!(Size::default(), rep.pixel_size());
    }

    #[test]
    fn make_thread_safe_gets_supported_reps_and_drops_source() {
        let _scale = setup();
        let (source, _last) = DynamicSource::new(Size::new(100, 200));
        let mut image = ImageSkia::with_source_size(Box::new(source), Size::new(100, 200));
        assert!(!image.is_thread_safe());
        image.make_thread_safe();
        assert!(image.is_thread_safe());
        // The supported scales 1x and 2x were made from the source.
        assert_eq!(2, image.image_reps().len());
        assert!(!image.add_representation(placeholder(1, 1, 3.0)));
    }

    #[test]
    fn source_deleted_while_it_runs_is_not_put_back() {
        /// A source that deletes itself from its storage when asked for an image.
        struct SelfDeleting {
            storage: Rc<RefCell<std::rc::Weak<ImageSkiaStorage>>>,
        }

        impl ImageSkiaSource for SelfDeleting {
            fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
                if let Some(storage) = self.storage.borrow().upgrade() {
                    storage.delete_source();
                }
                placeholder(10, 10, scale)
            }
        }

        let slot = Rc::new(RefCell::new(std::rc::Weak::new()));
        let storage = Rc::new(ImageSkiaStorage::new(
            Some(Box::new(SelfDeleting {
                storage: Rc::clone(&slot),
            })),
            Size::new(10, 10),
        ));
        *slot.borrow_mut() = Rc::downgrade(&storage);

        let rep = storage.fetch_from_source(1.0);
        assert_eq!(Some(1.0), rep.map(|rep| rep.scale()));
        assert!(!storage.has_source());
    }
}
