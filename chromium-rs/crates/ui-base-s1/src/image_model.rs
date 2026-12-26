// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/models/image_model.h`: the ways a model can give an icon or
//! image. Menus and buttons use it.
//!
//! The header has no `.cc` in this slice. Its inline functions are ported
//! exactly. The other `ImageModel` methods are ported as the header declares
//! them, except where the note at the end of this module says otherwise.

use std::rc::Rc;

use ui_color_s1::color_variant::{ColorProvider, ColorVariant};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::image::Image;
use ui_gfx_s1::image_skia::ImageSkia;

/// `gfx::VectorIcon`. The path data of a vector icon is in `ui/gfx`, which no
/// slice ports yet. A vector icon is therefore named by a static reference, and
/// two models hold the same icon when they hold the same reference, which is
/// what the C++ pointer comparison does.
#[derive(Debug, PartialEq, Eq)]
pub struct VectorIcon {
    /// The name of the icon, for debugging.
    pub name: &'static str,
}

/// `ui::VectorIconModel`: a vector icon, its colour and its size. It is used
/// only inside [`ImageModel`].
#[derive(Clone, Copy, Debug, Default)]
pub struct VectorIconModel {
    vector_icon: Option<&'static VectorIcon>,
    icon_size: i32,
    color: ColorVariant,
    badge_icon: Option<&'static VectorIcon>,
}

impl VectorIconModel {
    /// `ui::VectorIconModel` constructor with an icon.
    fn new(
        vector_icon: &'static VectorIcon,
        color: ColorVariant,
        icon_size: i32,
        badge_icon: Option<&'static VectorIcon>,
    ) -> Self {
        Self {
            vector_icon: Some(vector_icon),
            icon_size,
            color,
            badge_icon,
        }
    }

    /// `VectorIconModel::is_empty`.
    pub fn is_empty(&self) -> bool {
        self.vector_icon.is_none()
    }

    /// `VectorIconModel::vector_icon`.
    pub fn vector_icon(&self) -> Option<&'static VectorIcon> {
        self.vector_icon
    }

    /// `VectorIconModel::icon_size`.
    pub fn icon_size(&self) -> i32 {
        self.icon_size
    }

    /// `VectorIconModel::color`.
    pub fn color(&self) -> ColorVariant {
        self.color
    }

    /// `VectorIconModel::badge_icon`.
    pub fn badge_icon(&self) -> Option<&'static VectorIcon> {
        self.badge_icon
    }
}

/// The C++ `operator==` of `VectorIconModel` compares the icon pointers.
impl PartialEq for VectorIconModel {
    fn eq(&self, other: &Self) -> bool {
        same_icon(self.vector_icon, other.vector_icon)
            && self.icon_size == other.icon_size
            && self.color == other.color
            && same_icon(self.badge_icon, other.badge_icon)
    }
}

fn same_icon(a: Option<&'static VectorIcon>, b: Option<&'static VectorIcon>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => false,
    }
}

/// `ui::ImageModel::ImageGenerator`: makes an image for a colour provider, which
/// may be absent.
pub type ImageGenerator = Rc<dyn Fn(Option<&dyn ColorProvider>) -> ImageSkia>;

/// The generator and the size of the image that it makes.
#[derive(Clone)]
struct ImageGeneratorAndSize {
    generator: ImageGenerator,
    size: Size,
}

/// The representation that an [`ImageModel`] holds.
#[derive(Clone)]
enum Icon {
    Vector(VectorIconModel),
    Image(Image),
    Generator(ImageGeneratorAndSize),
}

/// `ui::ImageModel`: one of a vector icon, an image or an image generator.
#[derive(Clone)]
pub struct ImageModel {
    icon: Icon,
}

impl Default for ImageModel {
    fn default() -> Self {
        Self {
            icon: Icon::Vector(VectorIconModel::default()),
        }
    }
}

/// The C++ `operator==` compares the held alternative and then its value. A
/// generator is equal when it is the same callback and the size is the same.
impl PartialEq for ImageModel {
    fn eq(&self, other: &Self) -> bool {
        match (&self.icon, &other.icon) {
            (Icon::Vector(a), Icon::Vector(b)) => a == b,
            (Icon::Image(a), Icon::Image(b)) => a == b,
            (Icon::Generator(a), Icon::Generator(b)) => {
                Rc::ptr_eq(&a.generator, &b.generator) && a.size == b.size
            }
            _ => false,
        }
    }
}

impl ImageModel {
    /// `ImageModel::FromVectorIcon`. The C++ default colour is `kColorMenuIcon`,
    /// which the caller passes.
    pub fn from_vector_icon(
        vector_icon: &'static VectorIcon,
        color: ColorVariant,
        icon_size: i32,
        badge_icon: Option<&'static VectorIcon>,
    ) -> Self {
        Self {
            icon: Icon::Vector(VectorIconModel::new(
                vector_icon,
                color,
                icon_size,
                badge_icon,
            )),
        }
    }

    /// `ImageModel::FromImage`.
    pub fn from_image(image: Image) -> Self {
        Self {
            icon: Icon::Image(image),
        }
    }

    /// `ImageModel::FromImageSkia`.
    pub fn from_image_skia(image_skia: ImageSkia) -> Self {
        Self {
            icon: Icon::Image(Image::from_image_skia(image_skia)),
        }
    }

    /// `ImageModel::FromImageGenerator`. `size` must be the size of the image
    /// that `generator` returns.
    pub fn from_image_generator(generator: ImageGenerator, size: Size) -> Self {
        Self {
            icon: Icon::Generator(ImageGeneratorAndSize { generator, size }),
        }
    }

    /// `ImageModel::IsEmpty`: true for an empty vector icon or an empty image.
    pub fn is_empty(&self) -> bool {
        match &self.icon {
            Icon::Vector(vector) => vector.is_empty(),
            Icon::Image(image) => image.is_empty(),
            Icon::Generator(_) => false,
        }
    }

    /// `ImageModel::IsVectorIcon`.
    pub fn is_vector_icon(&self) -> bool {
        matches!(self.icon, Icon::Vector(_))
    }

    /// `ImageModel::IsImage`.
    pub fn is_image(&self) -> bool {
        matches!(self.icon, Icon::Image(_))
    }

    /// `ImageModel::IsImageGenerator`.
    pub fn is_image_generator(&self) -> bool {
        matches!(self.icon, Icon::Generator(_))
    }

    /// `ImageModel::Size`: a vector icon is square, with the icon size on each
    /// side.
    pub fn size(&self) -> Size {
        match &self.icon {
            Icon::Vector(vector) => Size::new(vector.icon_size(), vector.icon_size()),
            Icon::Image(image) => image.size(),
            Icon::Generator(generator) => generator.size,
        }
    }

    /// `ImageModel::GetVectorIcon`. Only valid when [`Self::is_vector_icon`] is
    /// true. Otherwise this gives an empty model.
    pub fn get_vector_icon(&self) -> VectorIconModel {
        match &self.icon {
            Icon::Vector(vector) => *vector,
            _ => VectorIconModel::default(),
        }
    }

    /// `ImageModel::GetImage`. Only valid when [`Self::is_image`] is true.
    /// Otherwise this gives an empty image.
    pub fn get_image(&self) -> Image {
        match &self.icon {
            Icon::Image(image) => image.clone(),
            _ => Image::default(),
        }
    }

    /// `ImageModel::GetImageGenerator`. Only valid when
    /// [`Self::is_image_generator`] is true. Otherwise this gives a generator
    /// that makes null images.
    pub fn get_image_generator(&self) -> ImageGenerator {
        match &self.icon {
            Icon::Generator(generator) => generator.generator.clone(),
            _ => Rc::new(|_: Option<&dyn ColorProvider>| ImageSkia::default()),
        }
    }
}

// Not ported here:
// - `ImageModel::FromResourceId` needs the resource bundle.
// - `ImageModel::Rasterize` paints vector icons with `gfx::CreateVectorIcon`,
//   which is in `ui/gfx` and not ported. It is not in this module.

#[cfg(test)]
mod tests {
    use super::*;

    static CIRCLE_ICON: VectorIcon = VectorIcon { name: "circle" };
    static RECT_ICON: VectorIcon = VectorIcon { name: "rect" };

    /// `ui::kColorMenuIcon`.
    fn menu_icon() -> ColorVariant {
        ColorVariant::from(ui_color_s1::color_id::COLOR_MENU_ICON)
    }

    fn generator_16() -> ImageGenerator {
        Rc::new(|_: Option<&dyn ColorProvider>| ImageSkia::default())
    }

    #[test]
    fn default_empty() {
        let image_model = ImageModel::default();
        assert!(image_model.is_empty());
        assert!(VectorIconModel::default().is_empty());
    }

    #[test]
    fn check_for_vector_icon() {
        let image_model = ImageModel::from_vector_icon(&CIRCLE_ICON, menu_icon(), 16, None);
        assert!(!image_model.is_empty());
        assert!(image_model.is_vector_icon());
        assert!(!image_model.is_image());
    }

    #[test]
    fn check_for_image_generator() {
        let image_model = ImageModel::from_image_generator(generator_16(), Size::new(16, 16));
        assert!(!image_model.is_empty());
        assert!(image_model.is_image_generator());
    }

    #[test]
    fn size_of_each_kind() {
        assert_eq!(ImageModel::default().size(), Size::new(0, 0));
        assert_eq!(
            ImageModel::from_vector_icon(&CIRCLE_ICON, menu_icon(), 16, None).size(),
            Size::new(16, 16)
        );
        assert_eq!(
            ImageModel::from_image_generator(generator_16(), Size::new(16, 16)).size(),
            Size::new(16, 16)
        );
    }

    #[test]
    fn assign_vector_icon() {
        let mut dest = VectorIconModel::default();
        let src =
            ImageModel::from_vector_icon(&CIRCLE_ICON, menu_icon(), 16, None).get_vector_icon();
        assert!(dest.is_empty());
        assert!(!src.is_empty());
        dest = src;
        assert!(!dest.is_empty());
    }

    #[test]
    fn equality() {
        let empty = ImageModel::default();
        assert!(empty == ImageModel::default());

        let circle = |color, size| ImageModel::from_vector_icon(&CIRCLE_ICON, color, size, None);
        let rect = ImageModel::from_vector_icon(&RECT_ICON, menu_icon(), 16, None);
        assert!(rect != circle(menu_icon(), 16));
        assert!(circle(menu_icon(), 16) == circle(menu_icon(), 16));
        assert!(circle(ColorVariant::Physical(0xFF00_FFFF), 16) != circle(menu_icon(), 16));
        assert!(
            circle(ColorVariant::Physical(0xFF00_FFFF), 1)
                != circle(ColorVariant::Physical(0xFF00_FFFF), 2)
        );

        let generator = generator_16();
        let generated = ImageModel::from_image_generator(generator.clone(), Size::new(16, 16));
        assert!(generated != ImageModel::default());
        assert!(
            generated == ImageModel::from_image_generator(generator.clone(), Size::new(16, 16))
        );
        assert!(generated != ImageModel::from_image_generator(generator_16(), Size::new(16, 16)));
        assert!(generated != ImageModel::from_image_generator(generator, Size::new(8, 8)));
    }

    #[test]
    fn vector_icon_model_accessors() {
        let model = VectorIconModel::new(&CIRCLE_ICON, menu_icon(), 24, Some(&RECT_ICON));
        assert!(!model.is_empty());
        assert!(std::ptr::eq(
            model.vector_icon().unwrap_or(&RECT_ICON),
            &CIRCLE_ICON
        ));
        assert_eq!(model.icon_size(), 24);
        assert_eq!(model.color(), menu_icon());
        assert!(model.badge_icon().is_some());
    }
}
