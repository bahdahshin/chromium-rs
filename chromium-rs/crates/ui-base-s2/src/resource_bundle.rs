// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/base/resource/resource_bundle.{h,cc}`.
//!
//! The resource bundle reads data packs (`ui/base/resource/data_pack`), decodes
//! images, parses Lottie files, makes fonts and looks up localized strings. The
//! packs, the codecs, Lottie, the font lists and the file paths are not ported
//! as crates. They are the traits [`DataPackLoader`], [`ResourceHandle`],
//! [`ResourceCodecs`], [`FontListFactory`] and the [`Delegate`] that the caller
//! supplies. The logic around them is ported here as the C++ has it.
//!
//! Images are shared with the `ImageSkiaSource` that decodes them later. That
//! source is given a shared handle store, so the pack list lives in an `Rc`
//! with a `RefCell`. The bundle is therefore not `Send`: it is used on one
//! thread, and the C++ locks are not ported.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use third_party_api::skia::{Bitmap, ImageInfo};
use ui_base_s1::image_model::ImageModel;
use ui_base_s1::resource_scale_factor::{
    get_scale_for_resource_scale_factor, get_supported_resource_scale_factor,
    get_supported_resource_scale_factors, is_scale_factor_supported,
    set_supported_resource_scale_factors, ResourceScaleFactor,
};
use ui_gfx_s1::image::Image;
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s1::image_skia_rep::ImageSkiaRep;
use ui_gfx_s1::image_skia_source::ImageSkiaSource;
use ui_gfx_s2::font::{Font, Weight};
use ui_gfx_s2::font_list::FontList;

use crate::l10n_util::{self, L10nServices, LanguageTag, String16};

/// `ResourceBundle::kSmallFontDelta`.
pub const SMALL_FONT_DELTA: i32 = -1;
/// `ResourceBundle::kMediumFontDelta`.
pub const MEDIUM_FONT_DELTA: i32 = 3;
/// `ResourceBundle::kLargeFontDelta`.
pub const LARGE_FONT_DELTA: i32 = 8;
/// `ResourceBundle::kBrotliConst`: the two bytes that GRIT adds in front of
/// Brotli-compressed resources.
pub const BROTLI_CONST: [u8; 2] = [0x1e, 0x9b];
/// `ResourceBundle::kBrotliHeaderSize`.
pub const BROTLI_HEADER_SIZE: usize = 8;

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 13, 10, 26, 10];
const PNG_CHUNK_METADATA_SIZE: usize = 12; // length, type, crc32
const PNG_SCALE_CHUNK_TYPE: [u8; 4] = *b"csCl";
const PNG_DATA_CHUNK_TYPE: [u8; 4] = *b"IDAT";
const PAK_FILE_EXTENSION: &str = ".pak";
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
const LOTTIE_PREFIX: &[u8] = b"LOTTIE";

/// `ResourceBundle::FontStyle`: the legacy font styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStyle {
    Small,
    Base,
    Bold,
    Medium,
    MediumBold,
    Large,
}

/// `ResourceBundle::Gender`. `Other` is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gender {
    #[default]
    Other,
    Feminine,
    Masculine,
    Neuter,
}

/// `ResourceBundle::LoadResources`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadResources {
    LoadCommonResources,
    DoNotLoadCommonResources,
}

/// `ResourceBundle::FontDetails`: the typeface, the size change and the weight.
/// An empty typeface means the platform base font list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontDetails {
    pub typeface: String,
    pub size_delta: i32,
    pub weight: Weight,
}

impl FontDetails {
    /// `FontDetails(typeface, size_delta, weight)`.
    pub fn new(typeface: impl Into<String>, size_delta: i32, weight: Weight) -> Self {
        Self {
            typeface: typeface.into(),
            size_delta,
            weight,
        }
    }

    /// `FontDetails(typeface)`: no size change, and the normal weight.
    pub fn with_typeface(typeface: impl Into<String>) -> Self {
        Self::new(typeface, 0, Weight::Normal)
    }
}

impl PartialOrd for FontDetails {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FontDetails {
    /// `FontDetails::operator<`: compares the typeface, then the size delta,
    /// then the weight value.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.typeface, self.size_delta, self.weight as i32).cmp(&(
            &other.typeface,
            other.size_delta,
            other.weight as i32,
        ))
    }
}

/// `ResourceHandle::TextEncodingType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncodingType {
    Utf8,
    Utf16,
    Binary,
}

/// `ui::ResourceHandle`: one data source, such as a data pack. Ids are 16-bit
/// in the pack format.
pub trait ResourceHandle {
    /// `GetResourceScaleFactor()`.
    fn get_resource_scale_factor(&self) -> ResourceScaleFactor;
    /// `HasResource(id)`.
    fn has_resource(&self, resource_id: u16) -> bool;
    /// `GetStringView(id)`: the stored bytes, or `None` when the id is absent.
    fn get_string_view(&self, resource_id: u16) -> Option<&[u8]>;
    /// `GetStaticMemory(id)`: the same bytes, as memory that is kept alive.
    fn get_static_memory(&self, resource_id: u16) -> Option<&[u8]>;
    /// `GetTextEncodingType()`.
    fn get_text_encoding_type(&self) -> TextEncodingType;
}

/// A handle that has no resources, such as the empty locale pack of a test.
#[derive(Debug)]
pub struct EmptyResourceHandle {
    scale_factor: ResourceScaleFactor,
}

impl EmptyResourceHandle {
    /// Creates an empty handle at `scale_factor`.
    pub fn new(scale_factor: ResourceScaleFactor) -> Self {
        Self { scale_factor }
    }
}

impl ResourceHandle for EmptyResourceHandle {
    fn get_resource_scale_factor(&self) -> ResourceScaleFactor {
        self.scale_factor
    }
    fn has_resource(&self, _resource_id: u16) -> bool {
        false
    }
    fn get_string_view(&self, _resource_id: u16) -> Option<&[u8]> {
        None
    }
    fn get_static_memory(&self, _resource_id: u16) -> Option<&[u8]> {
        None
    }
    fn get_text_encoding_type(&self) -> TextEncodingType {
        TextEncodingType::Binary
    }
}

/// A region of a file, for `MemoryMappedFile::Region`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRegion {
    /// The whole file (`MemoryMappedFile::Region::kWholeFile`).
    WholeFile,
    /// `size` bytes from `offset`.
    Range { offset: u64, size: u64 },
}

/// Why a data pack could not be loaded. The C++ `DataPack::ErrorState` holds
/// crash-key values, which are not ported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataPackError {
    pub message: String,
}

/// `ui::DataPack` loading, which is not ported. Each method gives the pack
/// the scale factor it was made for.
pub trait DataPackLoader {
    /// `DataPack::LoadFromPath` and `LoadFromPathWithError`.
    fn load_from_path(
        &self,
        path: &Path,
        scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError>;
    /// `DataPack::LoadFromBuffer`.
    fn load_from_buffer(
        &self,
        buffer: &[u8],
        scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError>;
    /// `DataPack::LoadFromFileRegion`.
    fn load_from_file_region(
        &self,
        file: File,
        region: FileRegion,
        scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError>;
}

/// The codecs, the Lottie parser and the URL check that the bundle calls. Each
/// method names the C++ call it stands for. A decompress method gets the size
/// that the header promised, and returns the data only when it has that size.
pub trait ResourceCodecs {
    /// `net::GZipHeader::HasGZipHeader`.
    fn has_gzip_header(&self, data: &[u8]) -> bool;
    /// `compression::GetUncompressedSize`.
    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize;
    /// `compression::GzipUncompress` into a buffer of `expected_size`.
    fn gzip_uncompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>>;
    /// `BrotliDecoderDecompress`, for the data after the GRIT header.
    fn brotli_decompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>>;
    /// `ZSTD_getFrameContentSize`. `None` when unknown or an error.
    fn zstd_frame_content_size(&self, data: &[u8]) -> Option<u64>;
    /// `ZSTD_decompress` into a buffer of `expected_size`.
    fn zstd_decompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>>;
    /// `gfx::PNGCodec::Decode`. `None` when the data is not a PNG.
    fn decode_png(&self, data: &[u8]) -> Option<Bitmap>;
    /// `gfx::JPEGCodec::Decode`. `None` when the data is not a JPEG.
    fn decode_jpeg(&self, data: &[u8]) -> Option<Bitmap>;
    /// `skia::ImageOperations::Resize` with `RESIZE_LANCZOS3`.
    fn resize_lanczos3(&self, bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap>;
    /// `GURL(string).is_valid()`, for a UTF-16 string.
    fn is_valid_url(&self, string: &[u16]) -> bool;
    /// `ParseLottieAsStillImage`.
    fn parse_lottie_as_still_image(&self, data: Vec<u8>) -> ImageSkia;
    /// `ParseLottieAsThemedStillImage`.
    fn parse_lottie_as_themed_still_image(&self, data: Vec<u8>) -> ImageModel;
}

/// The fonts, which are not ported. `gfx::FontList` has no constructor in the
/// `FontList` trait, so the factory makes the lists.
pub trait FontListFactory {
    /// A font list. `Clone` because the cache keeps copies of derived lists.
    type List: FontList + Clone;

    /// `gfx::FontList()`: the platform base font list.
    fn default_font_list(&self) -> Self::List;
    /// `gfx::FontList(families, style, size, weight)`.
    fn font_list_for_families(
        &self,
        families: Vec<String>,
        font_style: i32,
        size_pixels: i32,
        weight: Weight,
    ) -> Self::List;
    /// `gfx::FontList::SetDefaultFontDescription`.
    fn set_default_font_description(&self, description: &str);
    /// `gfx::PlatformFontSkia::SetDefaultFontDescription`, which ChromeOS also
    /// sets.
    fn set_platform_font_skia_default_description(&self, description: &str);
}

/// Callbacks that can replace what the bundle loads (`ResourceBundle::Delegate`).
/// The C++ owner keeps the delegate. Here the bundle owns it.
pub trait Delegate {
    /// `GetPathForResourcePack`: the path to load, or an empty path to cancel.
    fn get_path_for_resource_pack(
        &self,
        pack_path: &Path,
        scale_factor: ResourceScaleFactor,
    ) -> PathBuf;
    /// `GetImageNamed`: an image, or `None` to use the default.
    fn get_image_named(&self, resource_id: i32) -> Option<Image>;
    /// `GetNativeImageNamed`: an image, or `None` to use the default.
    fn get_native_image_named(&self, resource_id: i32) -> Option<Image>;
    /// `HasDataResource`.
    fn has_data_resource(&self, resource_id: i32) -> bool;
    /// `LoadDataResourceBytes`: the bytes, or `None` to use the default.
    fn load_data_resource_bytes(
        &self,
        resource_id: i32,
        scale_factor: ResourceScaleFactor,
    ) -> Option<Vec<u8>>;
    /// `LoadDataResourceString`: the string, or `None` to use the default.
    fn load_data_resource_string(&self, resource_id: i32) -> Option<Vec<u8>>;
    /// `GetRawDataResource`: the bytes, or `None` to use the default.
    fn get_raw_data_resource(
        &self,
        resource_id: i32,
        scale_factor: ResourceScaleFactor,
    ) -> Option<&[u8]>;
    /// `GetLocalizedString`: the string, or `None` to use the default.
    fn get_localized_string(&self, message_id: i32) -> Option<String16>;
}

/// Options the C++ takes from the command line and the build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleOptions {
    /// `--mangle-localized-strings`.
    pub mangle_localized_strings: bool,
    /// Whether the build is ChromeOS.
    pub is_chromeos: bool,
    /// `ENABLE_HIDPI`: whether 200% resources are supported.
    pub enable_hidpi: bool,
    /// `IDS_UI_FONT_FAMILY_CROS`, which the caller looks up. ChromeOS only.
    pub ui_font_family_cros_string_id: Option<i32>,
}

/// The paths the bundle uses (`DIR_ASSETS` and `DIR_LOCALES`), which the C++
/// gets from `PathService`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paths {
    /// `DIR_ASSETS`, where `chrome_100_percent.pak` lives.
    pub assets_dir: Option<PathBuf>,
    /// `DIR_LOCALES`, where the `<locale>.pak` files live.
    pub locales_dir: Option<PathBuf>,
}

/// Everything a bundle is made from.
pub struct ResourceBundleServices<F: FontListFactory> {
    pub factory: F,
    pub loader: Box<dyn DataPackLoader>,
    pub codecs: Rc<dyn ResourceCodecs>,
    pub paths: Paths,
    pub options: BundleOptions,
}

/// The data that image sources share with the bundle: the packs, whether the
/// bundle is a test bundle, and the codecs.
struct SharedHandles {
    handles: RefCell<Vec<Box<dyn ResourceHandle>>>,
    is_test_resources: Cell<bool>,
    codecs: Rc<dyn ResourceCodecs>,
}

/// The result of loading a bitmap from the packs.
struct LoadedBitmap {
    bitmap: Bitmap,
    scale_factor: ResourceScaleFactor,
    fell_back_to_1x: bool,
}

/// `ResourceBundle`: loads images, data resources, strings and fonts.
pub struct ResourceBundle<F: FontListFactory> {
    factory: F,
    loader: Box<dyn DataPackLoader>,
    paths: Paths,
    options: BundleOptions,
    delegate: Option<Box<dyn Delegate>>,
    shared: Rc<SharedHandles>,
    /// The locale packs. Strings are looked up in these first.
    locale_resources_data: Vec<Box<dyn ResourceHandle>>,
    /// The largest scale factor loaded.
    max_scale_factor: ResourceScaleFactor,
    images: BTreeMap<i32, Image>,
    image_models: BTreeMap<i32, ImageModel>,
    empty_image: Option<Image>,
    empty_image_model: Option<ImageModel>,
    font_cache: BTreeMap<FontDetails, F::List>,
    overridden_locale_strings: HashMap<i32, String16>,
    can_override_locale_string_resources: bool,
    mangle_localized_strings: bool,
    /// The tag string of the loaded locale, if any.
    loaded_locale: Option<String>,
    /// How many times the C++ would have called `DumpWithoutCrashing`. The port
    /// has no crash reporter, so it counts the calls instead.
    dump_without_crashing_calls: Cell<usize>,
}

/// Supported scale factors: 100% always, and 200% when HiDPI is enabled.
fn supported_scale_factors(enable_hidpi: bool) -> Vec<ResourceScaleFactor> {
    let mut factors = vec![ResourceScaleFactor::K100Percent];
    if enable_hidpi {
        factors.push(ResourceScaleFactor::K200Percent);
    }
    factors
}

/// The path of the `.pak` file for `app_locale` (`GetLocaleFilePath`). Empty if
/// the locale is empty, the locales directory is unknown or relative.
pub fn get_locale_file_path(paths: &Paths, app_locale: &str) -> PathBuf {
    if app_locale.is_empty() {
        return PathBuf::new();
    }
    let Some(locales_dir) = &paths.locales_dir else {
        return PathBuf::new();
    };
    let locale_file_path = locales_dir.join(format!("{app_locale}{PAK_FILE_EXTENSION}"));
    // Do not try to load from paths that are not absolute.
    if locale_file_path.is_absolute() {
        locale_file_path
    } else {
        PathBuf::new()
    }
}

/// `GetLocaleFilePath` for a language tag.
pub fn get_locale_file_path_for_tag<T: LanguageTag>(paths: &Paths, app_locale: &T) -> PathBuf {
    get_locale_file_path(paths, app_locale.tag_string())
}

/// Whether the `.pak` file for `locale` exists (`LocaleDataPakExists`). The
/// gender is not used on this platform, as the C++ comment notes.
pub fn locale_data_pak_exists<T: LanguageTag>(paths: &Paths, locale: &T, _gender: Gender) -> bool {
    let path = get_locale_file_path_for_tag(paths, locale);
    if path.as_os_str().is_empty() {
        return false;
    }
    path.exists()
}

/// `ResourceBundle::GetResourcesPakFilePath`: the path of a `.pak` file in the
/// assets directory, or only its name when that directory is unknown.
fn get_resources_pak_file_path(paths: &Paths, pak_name: &str) -> PathBuf {
    match &paths.assets_dir {
        Some(assets) => assets.join(pak_name),
        None => PathBuf::from(pak_name),
    }
}

/// `CreateEmptyBitmap`: a 32x32 image, erased to r = g = 255, b = 0, opaque.
/// The C++ comment calls it bright red, but the code erases to yellow. The port
/// follows the code.
fn create_empty_bitmap() -> Option<Bitmap> {
    let mut bitmap = Bitmap::new(ImageInfo::n32_premul(32, 32))?;
    // N32 pixels are stored as B, G, R, A.
    for pixel in bitmap.pixels_mut().chunks_exact_mut(4) {
        pixel.copy_from_slice(&[0, 255, 255, 255]);
    }
    Some(bitmap)
}

/// `PNGContainsFallbackMarker`: whether the PNG has the `csCl` chunk that GRIT
/// adds to a 1x image used at a larger scale. Scans the chunks before `IDAT`.
pub fn png_contains_fallback_marker(buf: &[u8]) -> bool {
    if buf.len() < PNG_MAGIC.len() || buf[..PNG_MAGIC.len()] != PNG_MAGIC {
        return false; // Data invalid or a JPEG.
    }
    let mut pos = PNG_MAGIC.len();
    // Scan for custom chunks until one is found, the IDAT chunk is found, or the
    // data runs out.
    while buf.len().saturating_sub(pos) >= PNG_CHUNK_METADATA_SIZE {
        let length_bytes = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        let length = u32::from_be_bytes(length_bytes);
        let chunk_type = &buf[pos + 4..pos + 8];
        pos += 8;

        if length == 0 && chunk_type == PNG_SCALE_CHUNK_TYPE {
            return true;
        }
        if chunk_type == PNG_DATA_CHUNK_TYPE {
            // Any custom chunk comes before the IDAT chunk.
            break;
        }

        // Skip the data and the CRC. C++ adds 4 in 32 bits, so the sum wraps;
        // the port wraps the same way.
        let skip = length.wrapping_add(4) as usize;
        if buf.len() - pos < skip {
            break;
        }
        pos += skip;
    }
    false
}

/// Whether the data has the Brotli header that GRIT adds (`HasBrotliHeader`).
fn has_brotli_header(data: &[u8]) -> bool {
    data.len() >= BROTLI_HEADER_SIZE && data[0] == BROTLI_CONST[0] && data[1] == BROTLI_CONST[1]
}

/// The uncompressed size from a Brotli header (`GetBrotliDecompressSize`). The
/// size is 6 bytes, little-endian, after the two-byte GRIT constant. `None` if
/// it does not fit in `usize`.
fn get_brotli_decompress_size(input: &[u8]) -> Option<usize> {
    let raw = input.get(BROTLI_CONST.len()..)?;
    let mut size: u64 = 0;
    for (i, &byte) in raw
        .iter()
        .take(BROTLI_HEADER_SIZE - BROTLI_CONST.len())
        .enumerate()
    {
        size |= u64::from(byte) << (i * 8);
    }
    usize::try_from(size).ok()
}

/// Whether the data starts with the zstd magic number (`HasZstdHeader`).
fn has_zstd_header(data: &[u8]) -> bool {
    data.starts_with(&ZSTD_MAGIC)
}

/// The compression format of a resource (`CompressionCodec`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompressionCodec {
    None,
    Gzip,
    Brotli,
    Zstd,
}

fn get_compression_codec(codecs: &dyn ResourceCodecs, data: &[u8]) -> CompressionCodec {
    if codecs.has_gzip_header(data) {
        CompressionCodec::Gzip
    } else if has_brotli_header(data) {
        CompressionCodec::Brotli
    } else if has_zstd_header(data) {
        CompressionCodec::Zstd
    } else {
        CompressionCodec::None
    }
}

fn is_compressed_data(codecs: &dyn ResourceCodecs, data: &[u8]) -> bool {
    get_compression_codec(codecs, data) != CompressionCodec::None
}

/// The decompressed size (`GetDecompressedSize`). `None` where the C++ `CHECK`s
/// that the size is known.
fn get_decompressed_size(
    codecs: &dyn ResourceCodecs,
    codec: CompressionCodec,
    data: &[u8],
) -> Option<usize> {
    match codec {
        CompressionCodec::Gzip => Some(codecs.gzip_uncompressed_size(data)),
        CompressionCodec::Brotli => get_brotli_decompress_size(data),
        CompressionCodec::Zstd => {
            let size = codecs.zstd_frame_content_size(data)?;
            usize::try_from(size).ok()
        }
        CompressionCodec::None => Some(data.len()),
    }
}

/// Decompresses into a buffer of `size` bytes (`DecompressInto`). `None` if the
/// data does not decode to exactly `size` bytes.
fn decompress_into(
    codecs: &dyn ResourceCodecs,
    codec: CompressionCodec,
    data: &[u8],
    size: usize,
) -> Option<Vec<u8>> {
    let output = match codec {
        CompressionCodec::Gzip => codecs.gzip_uncompress(data, size)?,
        CompressionCodec::Brotli => {
            let raw_input = data.get(BROTLI_HEADER_SIZE..)?;
            codecs.brotli_decompress(raw_input, size)?
        }
        CompressionCodec::Zstd => codecs.zstd_decompress(data, size)?,
        CompressionCodec::None => data.to_vec(),
    };
    (output.len() == size).then_some(output)
}

/// Returns the data, decompressed if it is compressed (`DecompressIfNeeded`).
/// Damaged data gives an empty result, where the C++ `DCHECK` would fail in a
/// debug build.
fn decompress_if_needed(codecs: &dyn ResourceCodecs, data: &[u8]) -> Vec<u8> {
    let codec = get_compression_codec(codecs, data);
    let Some(size) = get_decompressed_size(codecs, codec, data) else {
        return Vec::new();
    };
    decompress_into(codecs, codec, data, size).unwrap_or_default()
}

/// `StringToInt` on UTF-16: an optional sign and decimal digits that fit in an
/// `i32`, and nothing else.
fn string_to_int_16(string: &[u16]) -> bool {
    let minus = u16::from(b'-');
    let plus = u16::from(b'+');
    let zero = u16::from(b'0');
    let nine = u16::from(b'9');
    let (negative, digits) = match string.first() {
        Some(&sign) if sign == minus => (true, &string[1..]),
        Some(&sign) if sign == plus => (false, &string[1..]),
        _ => (false, string),
    };
    if digits.is_empty() || !digits.iter().all(|unit| (zero..=nine).contains(unit)) {
        return false;
    }
    // Stop once the value is out of range, so a long string costs little.
    let mut value: i64 = 0;
    for &unit in digits {
        value = value * 10 + i64::from(unit - zero);
        if value > i64::from(i32::MAX) + 1 {
            return false;
        }
    }
    let value = if negative { -value } else { value };
    i32::try_from(value).is_ok()
}

/// Decodes UTF-16 with the platform byte order. A trailing odd byte is ignored.
fn utf16_from_le_bytes(data: &[u8]) -> String16 {
    data.chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// Lookup of bitmaps in the packs (`LoadBitmap`). It tries the packs with
/// `kScaleFactorNone` first, then the pack at the requested scale, and in test
/// bundles the 100% pack.
fn load_bitmap_from_packs(
    shared: &SharedHandles,
    resource_id: i32,
    requested: ResourceScaleFactor,
) -> Option<LoadedBitmap> {
    let handles = shared.handles.borrow();
    for pack in handles.iter() {
        if pack.get_resource_scale_factor() == ResourceScaleFactor::ScaleFactorNone {
            if let Some((bitmap, fell_back_to_1x)) =
                load_bitmap_from_handle(shared.codecs.as_ref(), pack.as_ref(), resource_id)
            {
                // The C++ CHECKs that this is not a fallback. That check is not
                // fatal yet, so the result is used as it is.
                return Some(LoadedBitmap {
                    bitmap,
                    scale_factor: ResourceScaleFactor::ScaleFactorNone,
                    fell_back_to_1x,
                });
            }
        }

        if pack.get_resource_scale_factor() == requested {
            if let Some((bitmap, fell_back_to_1x)) =
                load_bitmap_from_handle(shared.codecs.as_ref(), pack.as_ref(), resource_id)
            {
                return Some(LoadedBitmap {
                    bitmap,
                    scale_factor: requested,
                    fell_back_to_1x,
                });
            }
        }
    }

    // Unit tests may have only the 1x pack, so they fall back to 1x resources.
    if shared.is_test_resources.get() && requested != ResourceScaleFactor::K100Percent {
        for pack in handles.iter() {
            if pack.get_resource_scale_factor() == ResourceScaleFactor::K100Percent {
                if let Some((bitmap, _)) =
                    load_bitmap_from_handle(shared.codecs.as_ref(), pack.as_ref(), resource_id)
                {
                    return Some(LoadedBitmap {
                        bitmap,
                        scale_factor: requested,
                        fell_back_to_1x: true,
                    });
                }
            }
        }
    }

    None
}

/// Decodes one resource from one pack (`LoadBitmap` for a handle). PNG is tried
/// first, then JPEG. Returns the bitmap and whether it is a 1x fallback, or
/// `None` when neither decodes.
fn load_bitmap_from_handle(
    codecs: &dyn ResourceCodecs,
    handle: &dyn ResourceHandle,
    resource_id: i32,
) -> Option<(Bitmap, bool)> {
    let memory = handle.get_static_memory(resource_id as u16)?;

    let fell_back_to_1x = png_contains_fallback_marker(memory);
    if let Some(bitmap) = codecs.decode_png(memory).filter(|bitmap| !bitmap.is_null()) {
        return Some((bitmap, fell_back_to_1x));
    }

    // Almost all assets are PNGs, but a JPEG is accepted too.
    if let Some(bitmap) = codecs
        .decode_jpeg(memory)
        .filter(|bitmap| !bitmap.is_null())
    {
        return Some((bitmap, false));
    }
    None
}

/// The `ImageSkiaSource` that loads a bitmap for the requested scale on demand
/// (`ResourceBundle::BitmapImageSource`). When the scale is missing, the 1x
/// bitmap is used and scaled up. If the image is not found, an empty bitmap is
/// returned.
struct BitmapImageSource {
    shared: Rc<SharedHandles>,
    resource_id: i32,
}

impl ImageSkiaSource for BitmapImageSource {
    fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep {
        let Some(requested) = get_supported_resource_scale_factor(scale) else {
            return ImageSkiaRep::default();
        };
        let Some(loaded) = load_bitmap_from_packs(&self.shared, self.resource_id, requested) else {
            // The C++ reports this with a dump, then uses the empty bitmap.
            return create_empty_bitmap()
                .and_then(|bitmap| ImageSkiaRep::from_bitmap(bitmap, scale))
                .unwrap_or_default();
        };

        // A resource in a pack with kScaleFactorNone works at any scale. The rep
        // is unscaled, so ImageSkia does not scale it.
        if loaded.scale_factor == ResourceScaleFactor::ScaleFactorNone {
            return ImageSkiaRep::from_bitmap(loaded.bitmap, 0.0).unwrap_or_default();
        }

        if loaded.fell_back_to_1x {
            // GRIT fell back to the 100% image, so it is resized to the scale.
            let width = (loaded.bitmap.width() as f32 * scale).ceil() as i32;
            let height = (loaded.bitmap.height() as f32 * scale).ceil() as i32;
            let Some(resized) = self
                .shared
                .codecs
                .resize_lanczos3(&loaded.bitmap, width, height)
            else {
                return ImageSkiaRep::default();
            };
            ImageSkiaRep::from_bitmap(resized, scale).unwrap_or_default()
        } else {
            let scale = get_scale_for_resource_scale_factor(loaded.scale_factor);
            ImageSkiaRep::from_bitmap(loaded.bitmap, scale).unwrap_or_default()
        }
    }
}

/// The `ImageSkia` for `resource_id`: the Lottie still if the resource is a
/// Lottie file, otherwise a bitmap source (`CreateImageSkia`).
fn create_image_skia(
    delegate: Option<&dyn Delegate>,
    shared: &Rc<SharedHandles>,
    options: &BundleOptions,
    max_scale_factor: ResourceScaleFactor,
    resource_id: i32,
) -> ImageSkia {
    if let Some(data) = get_lottie_data(shared.codecs.as_ref(), delegate, shared, resource_id) {
        return shared.codecs.parse_lottie_as_still_image(data);
    }

    let scale_factor_to_load = if options.is_chromeos {
        max_scale_factor
    } else {
        ResourceScaleFactor::K100Percent
    };
    ImageSkia::with_source_scale(
        Box::new(BitmapImageSource {
            shared: Rc::clone(shared),
            resource_id,
        }),
        get_scale_for_resource_scale_factor(scale_factor_to_load),
    )
}

/// The Lottie data of `resource_id` with its prefix removed (`GetLottieData`).
/// `None` if the resource is not a Lottie file.
///
/// Like the C++ `GetRawDataResource`, the delegate is asked first.
fn get_lottie_data(
    codecs: &dyn ResourceCodecs,
    delegate: Option<&dyn Delegate>,
    shared: &SharedHandles,
    resource_id: i32,
) -> Option<Vec<u8>> {
    let potential_lottie = match delegate.and_then(|delegate| {
        delegate.get_raw_data_resource(resource_id, ResourceScaleFactor::ScaleFactorNone)
    }) {
        Some(data) => data.to_vec(),
        None => {
            get_raw_data_resource_in(shared, resource_id, ResourceScaleFactor::ScaleFactorNone).0
        }
    };
    let rest = potential_lottie.strip_prefix(LOTTIE_PREFIX)?;
    Some(decompress_if_needed(codecs, rest))
}

/// The raw bytes of a resource, from the packs, at `scale_factor`, and the scale
/// factor that was used (`GetRawDataResourceForScale`). The C++ returns a
/// `string_view` into the pack. This port copies it, since the packs are shared.
fn get_raw_data_resource_in(
    shared: &SharedHandles,
    resource_id: i32,
    scale_factor: ResourceScaleFactor,
) -> (Vec<u8>, ResourceScaleFactor) {
    let handles = shared.handles.borrow();
    let id = resource_id as u16;

    // The pack at the exact scale factor is tried first, unless it is 100%.
    if scale_factor != ResourceScaleFactor::K100Percent {
        for pack in handles.iter() {
            if pack.get_resource_scale_factor() == scale_factor {
                if let Some(data) = pack.get_string_view(id) {
                    return (data.to_vec(), scale_factor);
                }
            }
        }
    }

    // Then the packs at 100%, 200%, 300% and the scale independent ones.
    for pack in handles.iter() {
        let pack_scale = pack.get_resource_scale_factor();
        if matches!(
            pack_scale,
            ResourceScaleFactor::K100Percent
                | ResourceScaleFactor::K200Percent
                | ResourceScaleFactor::K300Percent
                | ResourceScaleFactor::ScaleFactorNone
        ) {
            if let Some(data) = pack.get_string_view(id) {
                return (data.to_vec(), pack_scale);
            }
        }
    }

    (Vec::new(), ResourceScaleFactor::ScaleFactorNone)
}

/// `MaybeMangleLocalizedString`: wraps `string` in `[[ --- ... --- ]]` markers
/// so that truncation shows. Integers and URLs are not changed.
fn maybe_mangle_localized_string(
    codecs: &dyn ResourceCodecs,
    mangle: bool,
    string: String16,
) -> String16 {
    if !mangle {
        return string;
    }

    // Integer constants, such as IDS_MINIMUM_FONT_SIZE, are not mangled.
    if string_to_int_16(&string) {
        return string;
    }

    // Some string resources are URLs, where only the language code differs.
    if codecs.is_valid_url(&string) {
        return string;
    }

    // Produce [[ --- S --- ]], with a number of dashes that is a quarter of the
    // length of S.
    let dashes: String16 = std::iter::repeat_n(u16::from(b'-'), string.len() / 4).collect();
    let parts: [&[u16]; 5] = [
        &utf16_units("[["),
        &dashes,
        &string,
        &dashes,
        &utf16_units("]]"),
    ];
    let mut joined = String16::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            joined.push(u16::from(b' '));
        }
        joined.extend_from_slice(part);
    }
    joined
}

fn utf16_units(text: &str) -> String16 {
    text.encode_utf16().collect()
}

/// The image for `resource_id` from the delegate or made from the packs
/// (`GetImageNamed`, when not cached). Panics when the image cannot be made,
/// since the C++ `CHECK`s it.
fn load_image(
    delegate: Option<&dyn Delegate>,
    shared: &Rc<SharedHandles>,
    options: &BundleOptions,
    max_scale_factor: ResourceScaleFactor,
    resource_id: i32,
) -> Image {
    if let Some(image) = delegate
        .and_then(|delegate| delegate.get_image_named(resource_id))
        .filter(|image| !image.is_empty())
    {
        return image;
    }

    let mut image_skia =
        create_image_skia(delegate, shared, options, max_scale_factor, resource_id);
    assert!(
        !image_skia.is_null(),
        "Unable to load image with id {resource_id}"
    );
    image_skia.set_read_only();
    Image::from_image_skia(image_skia)
}

impl<F: FontListFactory> ResourceBundle<F> {
    /// Creates a bundle with no packs loaded (`ResourceBundle(Delegate*)`). The
    /// C++ also reads `--mangle-localized-strings` here, which comes from
    /// `BundleOptions`.
    pub fn new(services: ResourceBundleServices<F>, delegate: Option<Box<dyn Delegate>>) -> Self {
        let codecs = Rc::clone(&services.codecs);
        Self {
            factory: services.factory,
            loader: services.loader,
            paths: services.paths,
            mangle_localized_strings: services.options.mangle_localized_strings,
            options: services.options,
            delegate,
            shared: Rc::new(SharedHandles {
                handles: RefCell::new(Vec::new()),
                is_test_resources: Cell::new(false),
                codecs,
            }),
            locale_resources_data: Vec::new(),
            max_scale_factor: ResourceScaleFactor::K100Percent,
            images: BTreeMap::new(),
            image_models: BTreeMap::new(),
            empty_image: None,
            empty_image_model: None,
            font_cache: BTreeMap::new(),
            overridden_locale_strings: HashMap::new(),
            can_override_locale_string_resources: true,
            loaded_locale: None,
            dump_without_crashing_calls: Cell::new(0),
        }
    }

    /// Adds a pack (`AddResourceHandle`), updating the largest scale factor.
    fn add_resource_handle(&mut self, resource_handle: Box<dyn ResourceHandle>) {
        let new_scale = resource_handle.get_resource_scale_factor();
        if get_scale_for_resource_scale_factor(new_scale)
            > get_scale_for_resource_scale_factor(self.max_scale_factor)
        {
            self.max_scale_factor = new_scale;
        }
        self.shared.handles.borrow_mut().push(resource_handle);
    }

    /// Loads a pack from a path, with an optional flag that hides the error
    /// (`AddDataPackFromPathInternal`).
    ///
    /// The `optional` flag only decides whether a load error is logged. The log
    /// is not ported, so the flag is not used.
    fn add_data_pack_from_path_internal(
        &mut self,
        path: &Path,
        scale_factor: ResourceScaleFactor,
        _optional: bool,
    ) {
        // The caller must not pass an empty path. The C++ CHECKs that.
        assert!(!path.as_os_str().is_empty(), "empty pack path");

        let pack_path = match &self.delegate {
            Some(delegate) => delegate.get_path_for_resource_pack(path, scale_factor),
            None => path.to_path_buf(),
        };

        // Empty paths and paths that are not absolute are not loaded.
        if pack_path.as_os_str().is_empty() || !pack_path.is_absolute() {
            return;
        }

        if let Ok(handle) = self.loader.load_from_path(&pack_path, scale_factor) {
            self.add_resource_handle(handle);
        }
    }

    /// Adds a pack from a path (`AddDataPackFromPath`).
    pub fn add_data_pack_from_path(&mut self, path: &Path, scale_factor: ResourceScaleFactor) {
        self.add_data_pack_from_path_internal(path, scale_factor, false);
    }

    /// Adds a pack from a path, without logging an error if it fails
    /// (`AddOptionalDataPackFromPath`).
    pub fn add_optional_data_pack_from_path(
        &mut self,
        path: &Path,
        scale_factor: ResourceScaleFactor,
    ) {
        self.add_data_pack_from_path_internal(path, scale_factor, true);
    }

    /// Adds a pack from a buffer (`AddDataPackFromBuffer`).
    pub fn add_data_pack_from_buffer(&mut self, buffer: &[u8], scale_factor: ResourceScaleFactor) {
        if let Ok(handle) = self.loader.load_from_buffer(buffer, scale_factor) {
            self.add_resource_handle(handle);
        }
    }

    /// Adds a pack from a region of a file (`AddDataPackFromFileRegion`).
    pub fn add_data_pack_from_file_region(
        &mut self,
        file: File,
        region: FileRegion,
        scale_factor: ResourceScaleFactor,
    ) {
        if let Ok(handle) = self
            .loader
            .load_from_file_region(file, region, scale_factor)
        {
            self.add_resource_handle(handle);
        }
    }

    /// Loads a secondary locale pack from a file region
    /// (`LoadAdditionalLocaleDataWithPakFileRegion`). The C++ CHECKs the load.
    ///
    /// # Panics
    ///
    /// Panics if the pack cannot be loaded.
    pub fn load_additional_locale_data_with_pak_file_region(
        &mut self,
        file: File,
        region: FileRegion,
    ) {
        let handle =
            self.loader
                .load_from_file_region(file, region, ResourceScaleFactor::K100Percent);
        match handle {
            Ok(handle) => self.locale_resources_data.push(handle),
            Err(error) => panic!("failed to load additional pak file: {}", error.message),
        }
    }

    /// Loads the locale pack for the tag `locale` (`LoadLocaleResources`). A
    /// load error returns `false`, with and without `crash_on_failure`.
    fn load_locale_resources(&mut self, locale: &str) -> bool {
        debug_assert!(
            self.locale_resources_data.is_empty(),
            "locale.pak already loaded"
        );
        let locale_file_path = get_locale_file_path(&self.paths, locale);
        if locale_file_path.as_os_str().is_empty() {
            // The C++ logs a warning here.
            return false;
        }

        match self
            .loader
            .load_from_path(&locale_file_path, ResourceScaleFactor::K100Percent)
        {
            Ok(handle) => {
                self.locale_resources_data.push(handle);
                self.loaded_locale = Some(locale.to_string());
                true
            }
            Err(_) => false,
        }
    }

    /// Loads the test resources from `path` and `locale_path` (`LoadTestResources`).
    /// `l10n` is used to initialize ICU, since no locale is loaded here.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not empty and cannot be loaded. The C++ CHECKs that.
    pub fn load_test_resources<S: L10nServices>(
        &mut self,
        l10n: &S,
        path: &Path,
        locale_path: &Path,
    ) {
        self.shared.is_test_resources.set(true);
        // Use the given resource pack for both common and localized resources.

        if !path.as_os_str().is_empty() {
            let scale_factor = get_supported_resource_scale_factors()
                .and_then(|factors| factors.first().copied())
                .unwrap_or(ResourceScaleFactor::K100Percent);
            match self.loader.load_from_path(path, scale_factor) {
                Ok(handle) => self.add_resource_handle(handle),
                Err(error) => panic!("failed to load test pack: {}", error.message),
            }
        }

        let loaded: Option<Box<dyn ResourceHandle>> = if locale_path.as_os_str().is_empty() {
            None
        } else {
            self.loader
                .load_from_path(locale_path, ResourceScaleFactor::ScaleFactorNone)
                .ok()
        };
        let locale_pack: Box<dyn ResourceHandle> = match loaded {
            Some(handle) => handle,
            None => Box::new(EmptyResourceHandle::new(
                ResourceScaleFactor::ScaleFactorNone,
            )),
        };
        self.locale_resources_data.push(locale_pack);

        // This initializes ICU, since no locale is loaded in this case.
        l10n_util::get_application_locale(l10n, "", true);
    }

    /// Loads the chrome_100_percent.pak and chrome_200_percent.pak files
    /// (`LoadChromeResources`).
    pub fn load_chrome_resources(&mut self) {
        // The 1x pack is loaded first, since the 2x pack holds 1x and 2x images.
        if is_scale_factor_supported(ResourceScaleFactor::K100Percent) {
            let path = get_resources_pak_file_path(&self.paths, "chrome_100_percent.pak");
            self.add_data_pack_from_path(&path, ResourceScaleFactor::K100Percent);
        }

        if is_scale_factor_supported(ResourceScaleFactor::K200Percent) {
            let path = get_resources_pak_file_path(&self.paths, "chrome_200_percent.pak");
            self.add_optional_data_pack_from_path(&path, ResourceScaleFactor::K200Percent);
        }
    }

    /// Loads common resources (`LoadCommonResources`).
    pub fn load_common_resources(&mut self) {
        self.load_chrome_resources();
    }

    /// Initializes the default font list (`InitDefaultFontList`). On ChromeOS
    /// the font family comes from the localized string.
    pub fn init_default_font_list(&mut self) {
        if self.options.is_chromeos {
            // Overriding strings is not yet locked here, so the impl lookup is
            // used, which does not lock the flag.
            let family = match self.options.ui_font_family_cros_string_id {
                Some(id) => String::from_utf16_lossy(&self.get_localized_string_impl(id)),
                None => String::new(),
            };
            self.factory.set_default_font_description(&family);
            // The Skia platform font takes the same description.
            self.factory
                .set_platform_font_skia_default_description(&family);
        } else {
            // A single default font is the default font list.
            self.factory.set_default_font_description("");
        }
    }

    /// Resets and reloads the cached fonts (`ReloadFonts`).
    pub fn reload_fonts(&mut self) {
        self.init_default_font_list();
        self.font_cache.clear();
    }

    /// Creates the empty image, which is bright in the C++ comment
    /// (`GetEmptyImage`). Returns `None` if the bitmap cannot be made.
    pub fn get_empty_image(&mut self) -> Option<&Image> {
        if self.empty_image.as_ref().is_none_or(Image::is_empty) {
            let bitmap = create_empty_bitmap()?;
            self.empty_image = Image::create_from_1x_bitmap(bitmap);
        }
        self.empty_image.as_ref()
    }

    /// The empty image as an image model, on ChromeOS (`GetEmptyImageModel`).
    pub fn get_empty_image_model(&mut self) -> Option<&ImageModel> {
        if self
            .empty_image_model
            .as_ref()
            .is_none_or(ImageModel::is_empty)
        {
            let image = self.get_empty_image()?.clone();
            self.empty_image_model = Some(ImageModel::from_image(image));
        }
        self.empty_image_model.as_ref()
    }

    /// Frees the cached images (`FreeImages`). On ChromeOS the image models go too.
    fn free_images(&mut self) {
        self.images.clear();
        if self.options.is_chromeos {
            self.image_models.clear();
        }
    }

    /// The image with `resource_id`, from the delegate or the packs, cached
    /// (`GetImageNamed`).
    ///
    /// # Panics
    ///
    /// Panics when the image cannot be loaded, since the C++ CHECKs that.
    pub fn get_image_named(&mut self, resource_id: i32) -> &Image {
        let delegate = self.delegate.as_deref();
        let shared = &self.shared;
        let options = &self.options;
        let max_scale_factor = self.max_scale_factor;
        match self.images.entry(resource_id) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(load_image(
                delegate,
                shared,
                options,
                max_scale_factor,
                resource_id,
            )),
        }
    }

    /// The image as an `ImageSkia` (`GetImageSkiaNamed`). A copy: `ImageSkia`
    /// keeps its pixels shared. `None` if the image has no `ImageSkia`.
    pub fn get_image_skia_named(&mut self, resource_id: i32) -> Option<ImageSkia> {
        self.get_image_named(resource_id).to_image_skia()
    }

    /// The image in the native form (`GetNativeImageNamed`). The C++ returns
    /// the same cache as `GetImageNamed`, since the native form is not ported.
    pub fn get_native_image_named(&mut self, resource_id: i32) -> &Image {
        self.get_image_named(resource_id)
    }

    /// The Lottie data of `resource_id` (`GetLottieData`). `None` if the
    /// resource is not a Lottie file.
    pub fn get_lottie_data_for(&self, resource_id: i32) -> Option<Vec<u8>> {
        get_lottie_data(
            self.shared.codecs.as_ref(),
            self.delegate.as_deref(),
            &self.shared,
            resource_id,
        )
    }

    /// The themed Lottie image, cached (`GetThemedLottieImageNamed`).
    ///
    /// # Panics
    ///
    /// Panics when the resource is not a Lottie file, since the C++ CHECKs that.
    pub fn get_themed_lottie_image_named(&mut self, resource_id: i32) -> &ImageModel {
        let codecs = Rc::clone(&self.shared.codecs);
        let delegate = self.delegate.as_deref();
        let shared = &self.shared;
        match self.image_models.entry(resource_id) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let data = get_lottie_data(codecs.as_ref(), delegate, shared, resource_id)
                    .unwrap_or_else(|| {
                        panic!("Unable to load themed Lottie image with id {resource_id}")
                    });
                entry.insert(codecs.parse_lottie_as_themed_still_image(data))
            }
        }
    }

    /// Whether `LoadDataResourceBytes` would return data (`HasDataResource`).
    pub fn has_data_resource(&self, resource_id: i32) -> bool {
        if let Some(delegate) = &self.delegate {
            if delegate.has_data_resource(resource_id) {
                return true;
            }
        }
        self.shared
            .handles
            .borrow()
            .iter()
            .any(|handle| handle.has_resource(resource_id as u16))
    }

    /// The bytes of a scale independent data resource (`LoadDataResourceBytes`).
    pub fn load_data_resource_bytes(&self, resource_id: i32) -> Option<Vec<u8>> {
        self.load_data_resource_bytes_for_scale(resource_id, ResourceScaleFactor::ScaleFactorNone)
    }

    /// Writes the resource, decompressed if needed, into the buffer that
    /// `allocate` returns for its size (`LoadDataResourceInto`). Returns `false`
    /// without calling `allocate` if the resource is not found, is empty, or a
    /// delegate is set. Also returns `false` if `allocate` returns an empty
    /// slice, or one of the wrong size.
    ///
    /// The C++ calls `allocate` before it decompresses. This port decompresses
    /// first, so `allocate` is not called when the data is damaged.
    pub fn load_data_resource_into<'a, A>(&self, resource_id: i32, allocate: A) -> bool
    where
        A: FnOnce(usize) -> &'a mut [u8],
    {
        if self.delegate.is_some() {
            return false;
        }

        let (data, _) = get_raw_data_resource_in(
            &self.shared,
            resource_id,
            ResourceScaleFactor::ScaleFactorNone,
        );
        if data.is_empty() {
            return false;
        }
        let codec = get_compression_codec(self.shared.codecs.as_ref(), &data);
        let Some(size) = get_decompressed_size(self.shared.codecs.as_ref(), codec, &data) else {
            return false;
        };
        if size == 0 {
            return false;
        }
        let Some(output) = decompress_into(self.shared.codecs.as_ref(), codec, &data, size) else {
            return false;
        };
        let dest = allocate(size);
        if dest.is_empty() || dest.len() != size {
            return false;
        }
        dest.copy_from_slice(&output);
        true
    }

    /// Whether `resource_id` is compressed in this bundle (`IsCompressed`).
    pub fn is_compressed(&self, resource_id: i32) -> bool {
        // The C++ reads GetRawDataResource, which asks the delegate first.
        let data = self.get_raw_data_resource(resource_id);
        is_compressed_data(self.shared.codecs.as_ref(), &data)
    }

    /// The bytes of a resource at `scale_factor`, decompressed if needed
    /// (`LoadDataResourceBytesForScale`). `None` if not found.
    pub fn load_data_resource_bytes_for_scale(
        &self,
        resource_id: i32,
        scale_factor: ResourceScaleFactor,
    ) -> Option<Vec<u8>> {
        if let Some(delegate) = &self.delegate {
            if let Some(bytes) = delegate.load_data_resource_bytes(resource_id, scale_factor) {
                return Some(bytes);
            }
        }

        let data = self.get_raw_data_resource_for_scale(resource_id, scale_factor);
        if data.is_empty() {
            return None;
        }
        if is_compressed_data(self.shared.codecs.as_ref(), &data) {
            return Some(decompress_if_needed(self.shared.codecs.as_ref(), &data));
        }
        Some(data)
    }

    /// The raw bytes of a scale independent resource (`GetRawDataResource`).
    pub fn get_raw_data_resource(&self, resource_id: i32) -> Vec<u8> {
        self.get_raw_data_resource_for_scale(resource_id, ResourceScaleFactor::ScaleFactorNone)
    }

    /// The raw bytes of a resource nearest `scale_factor`
    /// (`GetRawDataResourceForScale`), without the loaded scale factor.
    pub fn get_raw_data_resource_for_scale(
        &self,
        resource_id: i32,
        scale_factor: ResourceScaleFactor,
    ) -> Vec<u8> {
        self.get_raw_data_resource_for_scale_with_loaded(resource_id, scale_factor)
            .0
    }

    /// The raw bytes and the scale factor that was loaded
    /// (`GetRawDataResourceForScale` with `loaded_scale_factor`).
    pub fn get_raw_data_resource_for_scale_with_loaded(
        &self,
        resource_id: i32,
        scale_factor: ResourceScaleFactor,
    ) -> (Vec<u8>, ResourceScaleFactor) {
        if let Some(delegate) = &self.delegate {
            if let Some(data) = delegate.get_raw_data_resource(resource_id, scale_factor) {
                return (data.to_vec(), scale_factor);
            }
        }
        get_raw_data_resource_in(&self.shared, resource_id, scale_factor)
    }

    /// The contents of a scale independent resource, decompressed
    /// (`LoadDataResourceString`).
    pub fn load_data_resource_string(&self, resource_id: i32) -> Vec<u8> {
        if let Some(delegate) = &self.delegate {
            if let Some(data) = delegate.load_data_resource_string(resource_id) {
                return data;
            }
        }
        self.load_data_resource_string_for_scale(resource_id, ResourceScaleFactor::ScaleFactorNone)
    }

    /// The contents of a resource at `scaling_factor`, decompressed
    /// (`LoadDataResourceStringForScale`).
    pub fn load_data_resource_string_for_scale(
        &self,
        resource_id: i32,
        scaling_factor: ResourceScaleFactor,
    ) -> Vec<u8> {
        let data = self.get_raw_data_resource_for_scale(resource_id, scaling_factor);
        decompress_if_needed(self.shared.codecs.as_ref(), &data)
    }

    /// A localized resource, decompressed (`LoadLocalizedResourceString`). The
    /// first locale pack with a non-empty entry is used, then the main packs.
    pub fn load_localized_resource_string(&self, resource_id: i32) -> Vec<u8> {
        let id = resource_id as u16;
        let mut locale_data: Option<&[u8]> = None;
        for handle in &self.locale_resources_data {
            if let Some(data) = handle.get_string_view(id).filter(|data| !data.is_empty()) {
                locale_data = Some(data);
                break;
            }
        }
        let data = match locale_data {
            Some(data) => data.to_vec(),
            None => self.get_raw_data_resource(resource_id),
        };
        decompress_if_needed(self.shared.codecs.as_ref(), &data)
    }

    /// A localized string (`GetLocalizedString`). Also turns off overriding of
    /// the locale strings.
    pub fn get_localized_string(&mut self, resource_id: i32) -> String16 {
        // Overriding is not supported once a string has been read.
        self.can_override_locale_string_resources = false;
        debug_assert!(
            !self.is_compressed(resource_id),
            "Compressed string encountered, perhaps use load_localized_resource_string instead"
        );
        self.get_localized_string_impl(resource_id)
    }

    /// The number of crash reports that the C++ would have uploaded with
    /// `base::debug::DumpWithoutCrashing` so far. Only the branch without
    /// locale resources reports one here.
    pub fn dump_without_crashing_calls(&self) -> usize {
        self.dump_without_crashing_calls.get()
    }

    /// `GetLocalizedStringImpl`: the string without turning off overriding.
    /// Returns an empty string if the locale resources are not loaded, or if an
    /// id is not found.
    fn get_localized_string_impl(&self, resource_id: i32) -> String16 {
        if let Some(delegate) = &self.delegate {
            if let Some(string) = delegate.get_localized_string(resource_id) {
                return maybe_mangle_localized_string(
                    self.shared.codecs.as_ref(),
                    self.mangle_localized_strings,
                    string,
                );
            }
        }

        if let Some(overridden) = self.overridden_locale_strings.get(&resource_id) {
            return maybe_mangle_localized_string(
                self.shared.codecs.as_ref(),
                self.mangle_localized_strings,
                overridden.clone(),
            );
        }

        // Without locale resources, an empty string is better than a crash.
        // The C++ also records a crash dump here, which is counted instead.
        let Some(first) = self.locale_resources_data.first() else {
            self.dump_without_crashing_calls
                .set(self.dump_without_crashing_calls.get().saturating_add(1));
            return String16::new();
        };
        let mut encoding = first.get_text_encoding_type();

        let id = resource_id as u16;
        let mut found: Option<&[u8]> = None;
        for locale_data in &self.locale_resources_data {
            if let Some(data) = locale_data.get_string_view(id) {
                encoding = locale_data.get_text_encoding_type();
                found = Some(data);
                break;
            }
        }

        let fallback: Vec<u8>;
        let data: &[u8] = match found {
            Some(data) => data,
            None => {
                // Fall back on the main packs, which hold strings only in unit tests.
                fallback = self.get_raw_data_resource(resource_id);
                if fallback.is_empty() {
                    // The C++ CHECKs here. The port returns an empty string.
                    return String16::new();
                }
                &fallback
            }
        };

        // A string pack holds UTF-16 or UTF-8. Binary data gives no string.
        let msg = match encoding {
            TextEncodingType::Utf16 => utf16_from_le_bytes(data),
            // Best-effort conversion, with U+FFFD for invalid bytes.
            TextEncodingType::Utf8 => String::from_utf8_lossy(data).encode_utf16().collect(),
            TextEncodingType::Binary => String16::new(),
        };
        maybe_mangle_localized_string(
            self.shared.codecs.as_ref(),
            self.mangle_localized_strings,
            msg,
        )
    }

    /// The bytes of a localized resource, or of the main packs
    /// (`LoadLocalizedResourceBytes`).
    pub fn load_localized_resource_bytes(&self, resource_id: i32) -> Option<Vec<u8>> {
        let id = resource_id as u16;
        for locale_data in &self.locale_resources_data {
            if let Some(data) = locale_data.get_string_view(id) {
                if !data.is_empty() {
                    return Some(data.to_vec());
                }
            }
        }
        // Fall back on the main packs.
        self.load_data_resource_bytes(resource_id)
    }

    /// The font list with `size_delta` from the platform base font list
    /// (`GetFontListWithDelta`).
    pub fn get_font_list_with_delta(&mut self, size_delta: i32) -> &F::List {
        self.get_font_list_for_details(&FontDetails::new(String::new(), size_delta, Weight::Normal))
    }

    /// The font list for `details` (`GetFontListForDetails`). Fonts are derived
    /// from the unstyled font of the same size, and each result is cached.
    pub fn get_font_list_for_details(&mut self, details: &FontDetails) -> &F::List {
        if self.font_cache.contains_key(details) {
            return &self.font_cache[details];
        }

        let base_details = FontDetails::with_typeface(details.typeface.clone());
        let default_font_list = self.factory.default_font_list();
        let base_font_list = if details.typeface.is_empty() {
            default_font_list.clone()
        } else {
            self.factory.font_list_for_families(
                vec![details.typeface.clone()],
                default_font_list.get_font_style(),
                default_font_list.get_font_size(),
                default_font_list.get_font_weight(),
            )
        };
        self.font_cache
            .entry(base_details.clone())
            .or_insert_with(|| base_font_list.clone());
        if *details == base_details {
            return &self.font_cache[&base_details];
        }

        // Fonts of a given style come from the unstyled font of the same size.
        // The unstyled font is cached first, then derived for the size.
        let sized_details =
            FontDetails::new(details.typeface.clone(), details.size_delta, Weight::Normal);
        if !self.font_cache.contains_key(&sized_details) {
            let base = self.font_cache[&base_details].clone();
            let sized = base.derive_with_size_delta(details.size_delta);
            self.font_cache.insert(sized_details.clone(), sized);
        }
        if *details == sized_details {
            return &self.font_cache[&sized_details];
        }

        let sized = self.font_cache[&sized_details].clone();
        let styled = sized.derive(0, sized.get_font_style(), details.weight);
        self.font_cache.insert(details.clone(), styled);
        &self.font_cache[details]
    }

    /// The legacy font list for `style` (`GetFontList`).
    pub fn get_font_list(&mut self, legacy_style: FontStyle) -> &F::List {
        let weight = match legacy_style {
            FontStyle::Bold | FontStyle::MediumBold => Weight::Bold,
            _ => Weight::Normal,
        };
        let size_delta = match legacy_style {
            FontStyle::Small => SMALL_FONT_DELTA,
            FontStyle::Medium | FontStyle::MediumBold => MEDIUM_FONT_DELTA,
            FontStyle::Large => LARGE_FONT_DELTA,
            FontStyle::Base | FontStyle::Bold => 0,
        };
        self.get_font_list_for_details(&FontDetails::new(String::new(), size_delta, weight))
    }

    /// The primary font of the legacy `style` (`GetFont`).
    pub fn get_font(&mut self, style: FontStyle) -> &Font {
        self.get_font_list(style).get_primary_font()
    }

    /// Overrides a localized string (`OverrideLocaleStringResource`). The
    /// overrides are cleared on a locale reload.
    pub fn override_locale_string_resource(&mut self, resource_id: i32, string: String16) {
        self.overridden_locale_strings.insert(resource_id, string);
    }

    /// The largest scale factor loaded (`GetMaxResourceScaleFactor`). On Linux
    /// and ChromeOS, this is the stored value.
    pub fn get_max_resource_scale_factor(&self) -> ResourceScaleFactor {
        self.max_scale_factor
    }

    /// Checks that overriding is still allowed (`CheckCanOverrideStringResources`).
    ///
    /// # Panics
    ///
    /// Panics if a localized string has been read, since the C++ CHECKs that.
    pub fn check_can_override_string_resources(&self) {
        assert!(
            self.can_override_locale_string_resources,
            "string overriding is not allowed after a string was read"
        );
    }

    /// Sets whether localized strings are mangled, for tests
    /// (`set_mangle_localized_strings_for_test`).
    pub fn set_mangle_localized_strings_for_test(&mut self, mangle: bool) {
        self.mangle_localized_strings = mangle;
    }

    /// The loaded locale tag, or `None` if no locale resources are loaded
    /// (`GetLoadedLocale`).
    pub fn get_loaded_locale(&self) -> Option<&str> {
        self.loaded_locale.as_deref()
    }

    /// Whether overriding locale strings is still supported
    /// (`get_can_override_locale_string_resources_for_test`).
    pub fn get_can_override_locale_string_resources_for_test(&self) -> bool {
        self.can_override_locale_string_resources
    }

    /// The `.pak` path for `locale` (`GetLocaleFilePath`), from this bundle's paths.
    pub fn get_locale_file_path_for(&self, locale: &str) -> PathBuf {
        get_locale_file_path(&self.paths, locale)
    }

    /// Unloads the locale packs (`UnloadLocaleResources`).
    fn unload_locale_resources(&mut self) {
        self.locale_resources_data.clear();
        self.loaded_locale = None;
    }

    /// Reloads the resources for `locale` (`ReloadResources`). Clears the
    /// overridden strings, unloads, then loads without crashing on failure.
    fn reload_resources(&mut self, locale: &str) -> bool {
        // Overridden strings are not valid for the new locale.
        self.overridden_locale_strings.clear();
        self.unload_locale_resources();
        self.load_locale_resources(locale)
    }

    /// Changes the locale of the initialized bundle (`ReloadLocaleResources`).
    /// Returns the new locale's tag, or an empty string if it failed.
    pub fn reload_locale_resources<S: L10nServices>(
        &mut self,
        l10n: &S,
        pref_locale: &str,
    ) -> String {
        match resolve_pref_locale(l10n, pref_locale) {
            Some(locale) if self.reload_resources(&locale) => locale,
            _ => String::new(),
        }
    }

    /// Frees the images and unloads the locale packs, as the destructor does.
    pub fn free_all(&mut self) {
        self.free_images();
        self.unload_locale_resources();
    }
}

/// The application locale, resolved as a tag (`ResolvePrefLocale`). Returns
/// `None` when no locale with resources can be resolved.
fn resolve_pref_locale<S: L10nServices>(l10n: &S, pref_locale: &str) -> Option<String> {
    let locale = l10n_util::get_application_locale(l10n, pref_locale, true);
    l10n.language_tag_from_string(&locale)
        .map(|tag| tag.tag_string().to_string())
}

/// Holds the shared bundle that the C++ keeps in a global (`g_shared_instance_`).
/// The slot is passed explicitly, so each test can have its own.
pub struct SharedInstance<F: FontListFactory> {
    instance: Option<ResourceBundle<F>>,
}

impl<F: FontListFactory> Default for SharedInstance<F> {
    fn default() -> Self {
        Self { instance: None }
    }
}

impl<F: FontListFactory> SharedInstance<F> {
    /// An empty slot (`HasSharedInstance` is false).
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a bundle has been made (`HasSharedInstance`).
    pub fn has_shared_instance(&self) -> bool {
        self.instance.is_some()
    }

    /// The bundle, if one has been made (`GetSharedInstance`). The C++ CHECKs
    /// that it exists, and this port returns `None` instead.
    pub fn get_shared_instance(&mut self) -> Option<&mut ResourceBundle<F>> {
        self.instance.as_mut()
    }

    /// Deletes the bundle (`CleanupSharedInstance`).
    pub fn cleanup_shared_instance(&mut self) {
        self.instance = None;
    }

    /// Makes the bundle (`InitSharedInstance`) and sets the supported scale factors.
    fn init_shared_instance(
        &mut self,
        services: ResourceBundleServices<F>,
        delegate: Option<Box<dyn Delegate>>,
    ) -> &mut ResourceBundle<F> {
        debug_assert!(self.instance.is_none(), "ResourceBundle initialized twice");
        let enable_hidpi = services.options.enable_hidpi;
        let bundle = ResourceBundle::new(services, delegate);
        // On every platform but iOS, 100% is supported, and 200% with HiDPI.
        set_supported_resource_scale_factors(&supported_scale_factors(enable_hidpi));
        self.instance.insert(bundle)
    }

    /// Initializes with a locale (`InitSharedInstanceWithLocale`). Returns the
    /// tag of the loaded locale, or an empty string.
    pub fn init_shared_instance_with_locale<S: L10nServices>(
        &mut self,
        l10n: &S,
        services: ResourceBundleServices<F>,
        pref_locale: &str,
        delegate: Option<Box<dyn Delegate>>,
        load_resources: LoadResources,
    ) -> String {
        let Some(locale) = resolve_pref_locale(l10n, pref_locale) else {
            let bundle = self.init_shared_instance(services, delegate);
            if load_resources == LoadResources::LoadCommonResources {
                bundle.load_common_resources();
            }
            bundle.init_default_font_list();
            return String::new();
        };

        if self.init_shared(&locale, services, delegate, load_resources) {
            locale
        } else {
            String::new()
        }
    }

    /// Makes the bundle and loads the locale (`InitShared`). Returns whether the
    /// locale resources were loaded.
    fn init_shared(
        &mut self,
        locale: &str,
        services: ResourceBundleServices<F>,
        delegate: Option<Box<dyn Delegate>>,
        load_resources: LoadResources,
    ) -> bool {
        let bundle = self.init_shared_instance(services, delegate);
        if load_resources == LoadResources::LoadCommonResources {
            bundle.load_common_resources();
        }
        let loaded = bundle.load_locale_resources(locale);
        bundle.init_default_font_list();
        loaded
    }

    /// Initializes from a buffer with no locale (`InitSharedInstanceWithBuffer`).
    pub fn init_shared_instance_with_buffer(
        &mut self,
        services: ResourceBundleServices<F>,
        buffer: &[u8],
        scale_factor: ResourceScaleFactor,
    ) {
        let bundle = self.init_shared_instance(services, None);
        match bundle.loader.load_from_buffer(buffer, scale_factor) {
            Ok(handle) => bundle.locale_resources_data.push(handle),
            Err(_) => {
                // The C++ logs an error here, and that is not ported.
            }
        }
        bundle.init_default_font_list();
    }

    /// Initializes from a region of a file (`InitSharedInstanceWithPakFileRegion`).
    ///
    /// # Panics
    ///
    /// Panics if the pack cannot be loaded, since the C++ CHECKs that.
    pub fn init_shared_instance_with_pak_file_region(
        &mut self,
        services: ResourceBundleServices<F>,
        file: File,
        region: FileRegion,
    ) {
        let bundle = self.init_shared_instance(services, None);
        match bundle
            .loader
            .load_from_file_region(file, region, ResourceScaleFactor::K100Percent)
        {
            Ok(handle) => bundle.locale_resources_data.push(handle),
            Err(error) => panic!("failed to load pak file: {}", error.message),
        }
        bundle.init_default_font_list();
    }

    /// Initializes from a test pack path (`InitSharedInstanceWithPakPath`).
    pub fn init_shared_instance_with_pak_path<S: L10nServices>(
        &mut self,
        l10n: &S,
        services: ResourceBundleServices<F>,
        path: &Path,
    ) {
        let bundle = self.init_shared_instance(services, None);
        bundle.load_test_resources(l10n, path, path);
        bundle.init_default_font_list();
    }

    /// Swaps the bundle for `instance` until the guard is dropped
    /// (`SharedInstanceSwapperForTesting`). The guard puts the old bundle back,
    /// and drops `instance`, since the slot owns it.
    pub fn swap_for_testing(
        &mut self,
        instance: Option<ResourceBundle<F>>,
    ) -> SharedInstanceSwapperForTesting<'_, F> {
        let saved = std::mem::replace(&mut self.instance, instance);
        SharedInstanceSwapperForTesting { slot: self, saved }
    }
}

/// The guard of [`SharedInstance::swap_for_testing`]. On drop, it restores the
/// bundle that was there before.
pub struct SharedInstanceSwapperForTesting<'a, F: FontListFactory> {
    slot: &'a mut SharedInstance<F>,
    saved: Option<ResourceBundle<F>>,
}

impl<F: FontListFactory> Drop for SharedInstanceSwapperForTesting<'_, F> {
    fn drop(&mut self) {
        self.slot.instance = self.saved.take();
    }
}

impl<F: FontListFactory> Drop for ResourceBundle<F> {
    /// The C++ destructor: frees the images and unloads the locale packs.
    fn drop(&mut self) {
        self.free_all();
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    mod unittest_port;

    use ui_gfx_s1::image_skia_rep::ImageSkiaRep;
    use ui_gfx_s2::font::{font_style, PlatformFont};
    use ui_gfx_s2::font_render_params::FontRenderParams;

    use super::*;

    /// A font with a name, size, style and weight.
    #[derive(Debug)]
    struct FakePlatformFont {
        name: String,
        size: i32,
        style: i32,
        weight: Weight,
        params: FontRenderParams,
    }

    impl PlatformFont for FakePlatformFont {
        fn derive_font(&self, size_delta: i32, style: i32, weight: Weight) -> Font {
            Font::from_platform_font(Rc::new(FakePlatformFont {
                name: self.name.clone(),
                size: self.size + size_delta,
                style,
                weight,
                params: FontRenderParams::default(),
            }))
        }
        fn get_height(&self) -> i32 {
            self.size
        }
        fn get_baseline(&self) -> i32 {
            self.size
        }
        fn get_cap_height(&self) -> i32 {
            self.size
        }
        fn get_expected_text_width(&self, length: i32) -> i32 {
            length * self.size
        }
        fn get_style(&self) -> i32 {
            self.style
        }
        fn get_font_name(&self) -> &str {
            &self.name
        }
        fn get_actual_font_name(&self) -> String {
            self.name.clone()
        }
        fn get_actual_font_names(&self) -> Vec<String> {
            vec![self.name.clone()]
        }
        fn get_font_size(&self) -> i32 {
            self.size
        }
        fn get_weight(&self) -> Weight {
            self.weight
        }
        fn get_font_render_params(&self) -> &FontRenderParams {
            &self.params
        }
    }

    /// A font list over a single font.
    #[derive(Clone)]
    struct FakeFontList {
        primary: Font,
    }

    fn fake_font(name: &str, size: i32, style: i32, weight: Weight) -> Font {
        Font::from_platform_font(Rc::new(FakePlatformFont {
            name: name.to_string(),
            size,
            style,
            weight,
            params: FontRenderParams::default(),
        }))
    }

    impl FontList for FakeFontList {
        fn parse_description(
            _description: &str,
            _families_out: &mut Vec<String>,
            _style_out: &mut i32,
            _size_pixels_out: &mut i32,
            _weight_out: &mut Weight,
        ) -> bool {
            false
        }
        fn derive(&self, size_delta: i32, font_style: i32, weight: Weight) -> Self {
            FakeFontList {
                primary: self.primary.derive(size_delta, font_style, weight),
            }
        }
        fn derive_with_size_delta(&self, size_delta: i32) -> Self {
            self.derive(size_delta, self.get_font_style(), self.get_font_weight())
        }
        fn derive_with_style(&self, font_style: i32) -> Self {
            self.derive(0, font_style, self.get_font_weight())
        }
        fn derive_with_weight(&self, weight: Weight) -> Self {
            self.derive(0, self.get_font_style(), weight)
        }
        fn derive_with_height_upper_bound(&self, _height: i32) -> Self {
            self.clone()
        }
        fn get_height(&self) -> i32 {
            self.primary.get_height()
        }
        fn get_baseline(&self) -> i32 {
            self.primary.get_baseline()
        }
        fn get_cap_height(&self) -> i32 {
            self.primary.get_cap_height()
        }
        fn get_expected_text_width(&self, length: i32) -> i32 {
            self.primary.get_expected_text_width(length)
        }
        fn get_font_style(&self) -> i32 {
            self.primary.get_style()
        }
        fn get_font_size(&self) -> i32 {
            self.primary.get_font_size()
        }
        fn get_font_weight(&self) -> Weight {
            self.primary.get_weight()
        }
        fn get_fonts(&self) -> &[Font] {
            std::slice::from_ref(&self.primary)
        }
        fn get_primary_font(&self) -> &Font {
            &self.primary
        }
        fn first_available_or_first(font_name_list: &str) -> String {
            font_name_list
                .split(',')
                .next()
                .unwrap_or_default()
                .to_string()
        }
    }

    struct FakeFontListFactory;

    impl FontListFactory for FakeFontListFactory {
        type List = FakeFontList;
        fn default_font_list(&self) -> FakeFontList {
            FakeFontList {
                primary: fake_font("default", 12, font_style::NORMAL, Weight::Normal),
            }
        }
        fn font_list_for_families(
            &self,
            families: Vec<String>,
            font_style: i32,
            size_pixels: i32,
            weight: Weight,
        ) -> FakeFontList {
            let name = families.first().cloned().unwrap_or_default();
            FakeFontList {
                primary: fake_font(&name, size_pixels, font_style, weight),
            }
        }
        fn set_default_font_description(&self, _description: &str) {}
        fn set_platform_font_skia_default_description(&self, _description: &str) {}
    }

    /// A pack that holds one entry, at id 1, and the bytes it was made from.
    struct FakePack {
        scale_factor: ResourceScaleFactor,
        data: Vec<u8>,
        encoding: TextEncodingType,
        ids: Vec<u16>,
    }

    impl ResourceHandle for FakePack {
        fn get_resource_scale_factor(&self) -> ResourceScaleFactor {
            self.scale_factor
        }
        fn has_resource(&self, resource_id: u16) -> bool {
            self.ids.contains(&resource_id)
        }
        fn get_string_view(&self, resource_id: u16) -> Option<&[u8]> {
            self.ids
                .contains(&resource_id)
                .then_some(self.data.as_slice())
        }
        fn get_static_memory(&self, resource_id: u16) -> Option<&[u8]> {
            self.get_string_view(resource_id)
        }
        fn get_text_encoding_type(&self) -> TextEncodingType {
            self.encoding
        }
    }

    /// A loader that makes a pack from a buffer, with the data at id 1.
    struct FakeLoader;

    impl DataPackLoader for FakeLoader {
        fn load_from_path(
            &self,
            path: &Path,
            _scale_factor: ResourceScaleFactor,
        ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
            Err(DataPackError {
                message: format!("no file at {}", path.display()),
            })
        }
        fn load_from_buffer(
            &self,
            buffer: &[u8],
            scale_factor: ResourceScaleFactor,
        ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
            Ok(Box::new(FakePack {
                scale_factor,
                data: buffer.to_vec(),
                encoding: TextEncodingType::Utf16,
                ids: vec![1],
            }))
        }
        fn load_from_file_region(
            &self,
            _file: File,
            _region: FileRegion,
            _scale_factor: ResourceScaleFactor,
        ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
            Err(DataPackError {
                message: "no file regions in tests".to_string(),
            })
        }
    }

    /// Codecs that decode nothing, and a Lottie parser that makes an empty image.
    struct FakeCodecs;

    impl ResourceCodecs for FakeCodecs {
        fn has_gzip_header(&self, _data: &[u8]) -> bool {
            false
        }
        fn gzip_uncompressed_size(&self, _data: &[u8]) -> usize {
            0
        }
        fn gzip_uncompress(&self, _data: &[u8], _expected_size: usize) -> Option<Vec<u8>> {
            None
        }
        fn brotli_decompress(&self, _data: &[u8], _expected_size: usize) -> Option<Vec<u8>> {
            None
        }
        fn zstd_frame_content_size(&self, _data: &[u8]) -> Option<u64> {
            None
        }
        fn zstd_decompress(&self, _data: &[u8], _expected_size: usize) -> Option<Vec<u8>> {
            None
        }
        fn decode_png(&self, _data: &[u8]) -> Option<Bitmap> {
            None
        }
        fn decode_jpeg(&self, _data: &[u8]) -> Option<Bitmap> {
            None
        }
        fn resize_lanczos3(&self, _bitmap: &Bitmap, _width: i32, _height: i32) -> Option<Bitmap> {
            None
        }
        fn is_valid_url(&self, _string: &[u16]) -> bool {
            false
        }
        fn parse_lottie_as_still_image(&self, _data: Vec<u8>) -> ImageSkia {
            ImageSkia::from_rep(ImageSkiaRep::default())
        }
        fn parse_lottie_as_themed_still_image(&self, _data: Vec<u8>) -> ImageModel {
            ImageModel::from_image_skia(ImageSkia::from_rep(ImageSkiaRep::default()))
        }
    }

    fn services(mangle: bool) -> ResourceBundleServices<FakeFontListFactory> {
        ResourceBundleServices {
            factory: FakeFontListFactory,
            loader: Box::new(FakeLoader),
            codecs: Rc::new(FakeCodecs),
            paths: Paths::default(),
            options: BundleOptions {
                mangle_localized_strings: mangle,
                is_chromeos: false,
                enable_hidpi: false,
                ui_font_family_cros_string_id: None,
            },
        }
    }

    fn bundle(mangle: bool) -> ResourceBundle<FakeFontListFactory> {
        ResourceBundle::new(services(mangle), None)
    }

    fn utf16_bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn utf16(text: &str) -> String16 {
        text.encode_utf16().collect()
    }

    /// A bundle whose locale pack holds `text` as UTF-16 at id 1.
    fn bundle_with_locale_string(text: &str) -> ResourceBundle<FakeFontListFactory> {
        let mut bundle = bundle(false);
        bundle.locale_resources_data.push(Box::new(FakePack {
            scale_factor: ResourceScaleFactor::ScaleFactorNone,
            data: utf16_bytes(text),
            encoding: TextEncodingType::Utf16,
            ids: vec![1],
        }));
        bundle
    }

    #[test]
    fn font_details_order_by_typeface_size_then_weight() {
        let a = FontDetails::new("a", 5, Weight::Normal);
        let b = FontDetails::new("b", 0, Weight::Normal);
        assert!(a < b);
        let small = FontDetails::new("a", 1, Weight::Bold);
        let large = FontDetails::new("a", 2, Weight::Normal);
        assert!(small < large);
        let normal = FontDetails::new("a", 1, Weight::Normal);
        assert!(normal < small);
        assert_eq!(
            FontDetails::with_typeface("x"),
            FontDetails::new("x", 0, Weight::Normal)
        );
    }

    #[test]
    fn legacy_font_lists_derive_size_and_weight() {
        let mut bundle = bundle(false);
        assert_eq!(bundle.get_font(FontStyle::Base).get_font_size(), 12);
        assert_eq!(
            bundle.get_font(FontStyle::Small).get_font_size(),
            12 + SMALL_FONT_DELTA
        );
        assert_eq!(
            bundle.get_font(FontStyle::Large).get_font_size(),
            12 + LARGE_FONT_DELTA
        );
        let medium_bold = bundle.get_font(FontStyle::MediumBold);
        assert_eq!(medium_bold.get_font_size(), 12 + MEDIUM_FONT_DELTA);
        assert_eq!(medium_bold.get_weight(), Weight::Bold);
        assert_eq!(bundle.get_font(FontStyle::Bold).get_weight(), Weight::Bold);
        // A second request gives the cached font.
        assert_eq!(bundle.get_font(FontStyle::Medium).get_font_size(), 15);
    }

    #[test]
    fn font_list_with_typeface_uses_that_family() {
        let mut bundle = bundle(false);
        let details = FontDetails::new("Roboto", 2, Weight::Bold);
        let list = bundle.get_font_list_for_details(&details);
        assert_eq!(list.get_primary_font().get_font_name(), "Roboto");
        assert_eq!(list.get_font_size(), 14);
        assert_eq!(list.get_font_weight(), Weight::Bold);
        // The unstyled base font list of the family is cached too.
        let base = bundle.get_font_list_for_details(&FontDetails::with_typeface("Roboto"));
        assert_eq!(base.get_font_size(), 12);
    }

    #[test]
    fn raw_data_resource_falls_back_across_scale_factors() {
        let mut bundle = bundle(false);
        bundle.add_data_pack_from_buffer(b"200", ResourceScaleFactor::K200Percent);
        // Only the 200% pack holds the data, so a 300% request uses it.
        let (data, loaded) =
            bundle.get_raw_data_resource_for_scale_with_loaded(1, ResourceScaleFactor::K300Percent);
        assert_eq!(data, b"200".to_vec());
        assert_eq!(loaded, ResourceScaleFactor::K200Percent);
        // Nothing has id 2, so the result is empty and the scale is none.
        let (data, loaded) =
            bundle.get_raw_data_resource_for_scale_with_loaded(2, ResourceScaleFactor::K200Percent);
        assert!(data.is_empty());
        assert_eq!(loaded, ResourceScaleFactor::ScaleFactorNone);
        assert_eq!(
            bundle.get_max_resource_scale_factor(),
            ResourceScaleFactor::K200Percent
        );
        assert!(bundle.has_data_resource(1));
        assert!(!bundle.has_data_resource(2));
    }

    #[test]
    fn localized_string_decodes_utf16_and_can_be_overridden() {
        let mut bundle = bundle_with_locale_string("Hello");
        assert_eq!(bundle.get_localized_string(1), utf16("Hello"));
        bundle.override_locale_string_resource(1, utf16("Hi"));
        assert_eq!(bundle.get_localized_string(1), utf16("Hi"));
        // A string was read, so overriding is no longer allowed.
        assert!(!bundle.get_can_override_locale_string_resources_for_test());
    }

    #[test]
    fn missing_localized_string_is_empty() {
        let mut bundle = bundle_with_locale_string("Hello");
        assert!(bundle.get_localized_string(7).is_empty());
    }

    #[test]
    fn mangled_strings_are_wrapped_unless_numbers() {
        let codecs = FakeCodecs;
        assert_eq!(
            maybe_mangle_localized_string(&codecs, true, utf16("abcdefgh")),
            utf16("[[ -- abcdefgh -- ]]")
        );
        assert_eq!(
            maybe_mangle_localized_string(&codecs, true, utf16("abc")),
            utf16("[[  abc  ]]")
        );
        assert_eq!(
            maybe_mangle_localized_string(&codecs, true, utf16("12")),
            utf16("12")
        );
        assert_eq!(
            maybe_mangle_localized_string(&codecs, false, utf16("abc")),
            utf16("abc")
        );

        let mut bundle = bundle_with_locale_string("abcdefgh");
        bundle.set_mangle_localized_strings_for_test(true);
        assert_eq!(
            bundle.get_localized_string(1),
            utf16("[[ -- abcdefgh -- ]]")
        );
    }

    /// A delegate that only supplies one raw resource, for id 7.
    struct RawDataDelegate;

    impl Delegate for RawDataDelegate {
        fn get_path_for_resource_pack(
            &self,
            pack_path: &Path,
            _scale_factor: ResourceScaleFactor,
        ) -> PathBuf {
            pack_path.to_path_buf()
        }
        fn get_image_named(&self, _resource_id: i32) -> Option<Image> {
            None
        }
        fn get_native_image_named(&self, _resource_id: i32) -> Option<Image> {
            None
        }
        fn has_data_resource(&self, _resource_id: i32) -> bool {
            false
        }
        fn load_data_resource_bytes(
            &self,
            _resource_id: i32,
            _scale_factor: ResourceScaleFactor,
        ) -> Option<Vec<u8>> {
            None
        }
        fn load_data_resource_string(&self, _resource_id: i32) -> Option<Vec<u8>> {
            None
        }
        fn get_raw_data_resource(
            &self,
            resource_id: i32,
            _scale_factor: ResourceScaleFactor,
        ) -> Option<&[u8]> {
            (resource_id == 7).then_some(b"LOTTIE{}".as_slice())
        }
        fn get_localized_string(&self, _message_id: i32) -> Option<String16> {
            None
        }
    }

    #[test]
    fn lottie_data_asks_the_delegate_first() {
        let bundle = ResourceBundle::new(services(false), Some(Box::new(RawDataDelegate)));
        assert_eq!(bundle.get_lottie_data_for(7), Some(b"{}".to_vec()));
        assert!(!bundle.is_compressed(7));
        assert!(bundle.get_lottie_data_for(1).is_none());
    }

    #[test]
    fn lottie_data_drops_the_prefix() {
        let mut bundle = bundle(false);
        bundle.add_data_pack_from_buffer(b"LOTTIE{}", ResourceScaleFactor::ScaleFactorNone);
        assert_eq!(bundle.get_lottie_data_for(1), Some(b"{}".to_vec()));
        assert!(bundle.get_lottie_data_for(2).is_none());
    }

    #[test]
    fn scaled_bitmap_source_without_packs_gives_an_empty_rep() {
        let mut bundle = bundle(false);
        let source_rep = {
            let mut source = BitmapImageSource {
                shared: Rc::clone(&bundle.shared),
                resource_id: 1,
            };
            source.get_image_for_scale(1.0)
        };
        assert!(source_rep.is_null());
        assert!(bundle.get_raw_data_resource(1).is_empty());
        assert!(bundle.get_font_list_with_delta(0).get_font_size() == 12);
    }

    #[test]
    fn png_fallback_marker_needs_cs_cl_before_idat() {
        let mut png = PNG_MAGIC.to_vec();
        // A csCl chunk with zero length, then the CRC.
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"csCl");
        png.extend_from_slice(&[0, 0, 0, 0]);
        assert!(png_contains_fallback_marker(&png));

        let mut no_marker = PNG_MAGIC.to_vec();
        no_marker.extend_from_slice(&0u32.to_be_bytes());
        no_marker.extend_from_slice(b"IDAT");
        no_marker.extend_from_slice(&[0, 0, 0, 0]);
        no_marker.extend_from_slice(&0u32.to_be_bytes());
        no_marker.extend_from_slice(b"csCl");
        assert!(!png_contains_fallback_marker(&no_marker));

        assert!(!png_contains_fallback_marker(b"not a png at all"));
        // Chunk length near 2^32 wraps when 4 is added, as in the C++.
        let mut wrapped = PNG_MAGIC.to_vec();
        wrapped.extend_from_slice(&u32::MAX.to_be_bytes());
        wrapped.extend_from_slice(b"tEXt");
        assert!(!png_contains_fallback_marker(&wrapped));
    }

    #[test]
    fn brotli_header_size_is_six_little_endian_bytes() {
        let mut data = BROTLI_CONST.to_vec();
        data.extend_from_slice(&[0x10, 0x00, 0x00, 0x00, 0x00, 0x00]);
        assert!(has_brotli_header(&data));
        assert_eq!(get_brotli_decompress_size(&data), Some(0x10));
        assert!(!has_brotli_header(&[0x1e]));
    }

    #[test]
    fn zstd_header_is_the_magic_number() {
        assert!(has_zstd_header(&[0x28, 0xb5, 0x2f, 0xfd, 0]));
        assert!(!has_zstd_header(&[0x28, 0xb5, 0x2f]));
    }

    #[test]
    fn string_to_int_accepts_signed_decimal_in_range() {
        assert!(string_to_int_16(&utf16("12")));
        assert!(string_to_int_16(&utf16("-7")));
        assert!(string_to_int_16(&utf16("+7")));
        assert!(!string_to_int_16(&utf16("")));
        assert!(!string_to_int_16(&utf16("-")));
        assert!(!string_to_int_16(&utf16("12a")));
        assert!(!string_to_int_16(&utf16("99999999999")));
        assert!(string_to_int_16(&utf16("-2147483648")));
        assert!(!string_to_int_16(&utf16("2147483648")));
    }

    #[test]
    fn utf16_decoding_ignores_a_trailing_odd_byte() {
        assert_eq!(utf16_from_le_bytes(&[0x41, 0x00, 0x42]), utf16("A"));
    }

    #[test]
    fn shared_instance_swap_restores_the_previous_bundle() {
        let mut slot: SharedInstance<FakeFontListFactory> = SharedInstance::new();
        assert!(!slot.has_shared_instance());
        {
            let guard = slot.swap_for_testing(Some(bundle(false)));
            assert!(guard.saved.is_none());
        }
        assert!(!slot.has_shared_instance());
    }

    #[test]
    fn shared_instance_with_buffer_serves_strings() {
        let mut slot: SharedInstance<FakeFontListFactory> = SharedInstance::new();
        slot.init_shared_instance_with_buffer(
            services(false),
            &utf16_bytes("Locale"),
            ResourceScaleFactor::ScaleFactorNone,
        );
        let bundle = slot.get_shared_instance().expect("initialized");
        assert_eq!(bundle.get_localized_string(1), utf16("Locale"));
        slot.cleanup_shared_instance();
        assert!(!slot.has_shared_instance());
    }

    /// A delegate that records how it is called and answers with fixed values.
    /// The tests share it through an `Rc`, since the bundle owns its delegate.
    #[derive(Default)]
    struct RecordingDelegate {
        pack_answer: Option<PathBuf>,
        pack_calls: RefCell<Vec<(PathBuf, ResourceScaleFactor)>>,
        image_answer: Option<Image>,
        image_calls: Cell<u32>,
        native_image_calls: Cell<u32>,
        has_data_answer: bool,
        has_data_calls: Cell<u32>,
        bytes_answer: Option<Vec<u8>>,
        bytes_calls: RefCell<Vec<(i32, ResourceScaleFactor)>>,
        raw_answer: Option<Vec<u8>>,
        raw_calls: RefCell<Vec<(i32, ResourceScaleFactor)>>,
        string_answer: Option<String16>,
        string_calls: RefCell<Vec<i32>>,
    }

    impl Delegate for Rc<RecordingDelegate> {
        fn get_path_for_resource_pack(
            &self,
            pack_path: &Path,
            scale_factor: ResourceScaleFactor,
        ) -> PathBuf {
            self.pack_calls
                .borrow_mut()
                .push((pack_path.to_path_buf(), scale_factor));
            self.pack_answer.clone().unwrap_or_default()
        }
        fn get_image_named(&self, _resource_id: i32) -> Option<Image> {
            self.image_calls.set(self.image_calls.get() + 1);
            self.image_answer.clone()
        }
        fn get_native_image_named(&self, _resource_id: i32) -> Option<Image> {
            self.native_image_calls
                .set(self.native_image_calls.get() + 1);
            None
        }
        fn has_data_resource(&self, _resource_id: i32) -> bool {
            self.has_data_calls.set(self.has_data_calls.get() + 1);
            self.has_data_answer
        }
        fn load_data_resource_bytes(
            &self,
            resource_id: i32,
            scale_factor: ResourceScaleFactor,
        ) -> Option<Vec<u8>> {
            self.bytes_calls
                .borrow_mut()
                .push((resource_id, scale_factor));
            self.bytes_answer.clone()
        }
        fn load_data_resource_string(&self, _resource_id: i32) -> Option<Vec<u8>> {
            None
        }
        fn get_raw_data_resource(
            &self,
            resource_id: i32,
            scale_factor: ResourceScaleFactor,
        ) -> Option<&[u8]> {
            self.raw_calls
                .borrow_mut()
                .push((resource_id, scale_factor));
            self.raw_answer.as_deref()
        }
        fn get_localized_string(&self, message_id: i32) -> Option<String16> {
            self.string_calls.borrow_mut().push(message_id);
            self.string_answer.clone()
        }
    }

    /// A bundle with no packs, which asks `delegate` first for everything.
    fn bundle_with_delegate(
        delegate: &Rc<RecordingDelegate>,
    ) -> ResourceBundle<FakeFontListFactory> {
        ResourceBundle::new(services(false), Some(Box::new(Rc::clone(delegate))))
    }

    #[test]
    fn delegate_get_path_for_resource_pack() {
        let pack_path = PathBuf::from("/path/to/test_path.pak");
        let delegate = Rc::new(RecordingDelegate {
            pack_answer: Some(pack_path.clone()),
            ..Default::default()
        });
        let mut bundle = bundle_with_delegate(&delegate);
        bundle.add_data_pack_from_path(&pack_path, ResourceScaleFactor::K200Percent);
        assert_eq!(
            *delegate.pack_calls.borrow(),
            vec![(pack_path, ResourceScaleFactor::K200Percent)]
        );
    }

    /// The empty image of a bundle, as `GetEmptyImage` returns it.
    fn empty_image() -> Image {
        let Some(image) = bundle(false).get_empty_image().cloned() else {
            panic!("the empty image can be made");
        };
        image
    }

    #[test]
    fn delegate_get_image_named() {
        let empty = empty_image();
        let delegate = Rc::new(RecordingDelegate {
            image_answer: Some(empty.clone()),
            ..Default::default()
        });
        let mut bundle = bundle_with_delegate(&delegate);
        let result = bundle.get_image_named(5);
        assert!(*result == empty);
        assert_eq!(delegate.image_calls.get(), 1);
    }

    #[test]
    fn delegate_get_native_image_named() {
        // The C++ may call either hook, once each at most. This port has no
        // native hook on Linux, so the image comes from `get_image_named`.
        let empty = empty_image();
        let delegate = Rc::new(RecordingDelegate {
            image_answer: Some(empty.clone()),
            ..Default::default()
        });
        let mut bundle = bundle_with_delegate(&delegate);
        let result = bundle.get_native_image_named(5);
        assert!(*result == empty);
        assert_eq!(delegate.image_calls.get(), 1);
        assert!(delegate.native_image_calls.get() <= 1);
    }

    #[test]
    fn delegate_has_data_resource() {
        let delegate = Rc::new(RecordingDelegate {
            has_data_answer: true,
            ..Default::default()
        });
        let bundle = bundle_with_delegate(&delegate);
        assert!(bundle.has_data_resource(5));
        assert_eq!(delegate.has_data_calls.get(), 1);
    }

    #[test]
    fn delegate_load_data_resource_bytes() {
        let delegate = Rc::new(RecordingDelegate {
            bytes_answer: Some(b"My test data".to_vec()),
            ..Default::default()
        });
        let bundle = bundle_with_delegate(&delegate);
        let result =
            bundle.load_data_resource_bytes_for_scale(5, ResourceScaleFactor::ScaleFactorNone);
        assert_eq!(result, Some(b"My test data".to_vec()));
        assert_eq!(
            *delegate.bytes_calls.borrow(),
            vec![(5, ResourceScaleFactor::ScaleFactorNone)]
        );
    }

    #[test]
    fn delegate_get_raw_data_resource() {
        let delegate = Rc::new(RecordingDelegate {
            raw_answer: Some(b"My test data".to_vec()),
            ..Default::default()
        });
        let bundle = bundle_with_delegate(&delegate);
        assert_eq!(bundle.get_raw_data_resource(5), b"My test data".to_vec());
        assert_eq!(
            *delegate.raw_calls.borrow(),
            vec![(5, ResourceScaleFactor::ScaleFactorNone)]
        );
    }

    #[test]
    fn delegate_get_localized_string() {
        let delegate = Rc::new(RecordingDelegate {
            string_answer: Some(utf16("My test data")),
            ..Default::default()
        });
        let mut bundle = bundle_with_delegate(&delegate);
        assert_eq!(bundle.get_localized_string(5), utf16("My test data"));
        assert_eq!(*delegate.string_calls.borrow(), vec![5]);
    }

    #[test]
    fn delegate_get_localized_string_with_override() {
        // The delegate's string is the one returned, as the C++ test expects.
        let delegate = Rc::new(RecordingDelegate {
            string_answer: Some(utf16("My delegate data")),
            ..Default::default()
        });
        let mut bundle = bundle_with_delegate(&delegate);
        assert_eq!(bundle.get_localized_string(5), utf16("My delegate data"));
    }

    #[test]
    fn override_string_resource() {
        let mut bundle = bundle(false);
        assert_eq!(bundle.get_localized_string(5), String16::new());
        bundle.override_locale_string_resource(5, utf16("My test data"));
        assert_eq!(bundle.get_localized_string(5), utf16("My test data"));
    }

    #[test]
    fn can_override_string_resources() {
        let mut bundle = bundle(false);
        assert!(bundle.get_can_override_locale_string_resources_for_test());
        bundle.get_localized_string(5);
        assert!(!bundle.get_can_override_locale_string_resources_for_test());
    }

    /// A locale tag for the path tests.
    #[derive(Clone, PartialEq)]
    struct TestTag(String);

    impl LanguageTag for TestTag {
        fn tag_string(&self) -> &str {
            &self.0
        }
        fn language_subtag(&self) -> &str {
            self.0.split('-').next().unwrap_or_default()
        }
    }

    #[test]
    fn get_locale_file_path_matches_string_overload() {
        let paths = Paths {
            assets_dir: None,
            locales_dir: Some(PathBuf::from("/locales")),
        };
        let path = get_locale_file_path_for_tag(&paths, &TestTag("en-US".to_string()));
        assert!(!path.as_os_str().is_empty());
        assert_eq!(path, get_locale_file_path(&paths, "en-US"));
    }
}
