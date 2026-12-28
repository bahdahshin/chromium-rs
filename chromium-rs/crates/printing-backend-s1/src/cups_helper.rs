// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `printing/backend/cups_helper.h` and `cups_helper.cc`: PPD parsing for the
//! semantic capabilities of a printer, and the connection to a CUPS print
//! server.
//!
//! The CUPS library is not in any crate. The calls the C++ makes on it are the
//! traits [`PpdLibrary`], [`PpdFile`] and [`CupsHttp`], which the caller
//! supplies. The logic around them is ported here.

use chromeos_ash_s12::printing_utils::{
    get_default_paper_size_from_locale_microns, sizes_equal_within_epsilon, LocalePaperSizes,
};
use chromium_base::strings::{is_string_utf8, string_to_int};
use chromium_mojom::printing::mojom::print::{ColorModel, DuplexMode};
use printing_s1::print_job_constants_cups::{
    K_AUTO, K_BLACK, K_CMY, K_CMYK, K_CMY_K, K_COLOR, K_CUPS_BROTHER_MONO_COLOR,
    K_CUPS_BROTHER_PRINT_QUALITY, K_CUPS_CANON_CNIJ_GRAY_SCALE, K_CUPS_CANON_CN_COLOR_MODE,
    K_CUPS_COLOR_MODE, K_CUPS_COLOR_MODEL, K_CUPS_EPSON_INK, K_CUPS_HP_COLOR_MODE,
    K_CUPS_HP_PJL_COLOR_AS_GRAY, K_CUPS_KONICA_MINOLTA_SELECT_COLOR, K_CUPS_LEXMARK_BLW,
    K_CUPS_OKI_CONTROL, K_CUPS_PRINTOUT_MODE, K_CUPS_PROCESS_COLOR_MODEL, K_CUPS_SHARP_ARC_MODE,
    K_CUPS_XEROX_XRX_COLOR, K_CUPS_XEROX_XR_OUTPUT_COLOR, K_DRAFT_GRAY, K_EPSON_COLOR,
    K_EPSON_MONO, K_FULL_COLOR, K_GRAY, K_GRAYSCALE, K_GREYSCALE, K_HIGH_GRAY, K_HP_COLOR_PRINT,
    K_HP_GRAYSCALE_PRINT, K_HP_PJL_COLOR_AS_GRAY_NO, K_HP_PJL_COLOR_AS_GRAY_YES, K_KCMY,
    K_LEXMARK_BLW_FALSE, K_LEXMARK_BLW_TRUE, K_MONO, K_MONOCHROME, K_NORMAL_GRAY, K_ONE,
    K_PRINT_AS_COLOR, K_PRINT_AS_GRAYSCALE, K_RGB, K_RGB16, K_RGBA, K_SAMSUNG_COLOR_FALSE,
    K_SAMSUNG_COLOR_TRUE, K_SHARP_CMBW, K_SHARP_CM_COLOR, K_XEROX_AUTOMATIC, K_XEROX_BW, K_ZERO,
};
use printing_s1::units::{convert_unit, K_DEFAULT_PDF_DPI, K_MICRONS_PER_INCH, K_POINTS_PER_INCH};
use services_on_device_model_s1::print_backend::{Paper, PrinterSemanticCapsAndDefaults};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

/// `kCupsTimeoutMs` of the header: the time to wait for individual CUPS calls.
pub const K_CUPS_TIMEOUT_MS: i32 = 3000;

/// `kCupsTimeout`, `base::Seconds(5)`, in milliseconds. It is the timeout of
/// `HttpConnect2`.
pub const CUPS_TIMEOUT_MS: i64 = 5000;

/// `PORT_UNSPECIFIED` of `url::`, from `url-s1` (`parsed.rs`).
const PORT_UNSPECIFIED: i32 = -1;

/// The default port of IPP print servers.
const DEFAULT_IPP_SERVER_PORT: i32 = 631;

/// `AF_UNSPEC`. The value is not compared with a system header in the tree.
const AF_UNSPEC: i32 = 0;

/// CUPS default max copies value (parsed from kCupsMaxCopies PPD attribute).
const DEFAULT_MAX_COPIES: i32 = 9999;
const CUPS_MAX_COPIES: &str = "cupsMaxCopies";
const COLOR_DEVICE: &str = "ColorDevice";
const DUPLEX: &str = "Duplex";
const DUPLEX_NONE: &str = "None";
const DUPLEX_NO_TUMBLE: &str = "DuplexNoTumble";
const DUPLEX_TUMBLE: &str = "DuplexTumble";
const PAGE_SIZE: &str = "PageSize";
/// Brother printer specific options.
const BROTHER_DUPLEX: &str = "BRDuplex";
const DEFAULT_RESOLUTION: &str = "DefaultResolution";
/// Resolution options, in the order they are looked up.
const RESOLUTIONS: [&str; 7] = [
    "Resolution",
    "JCLResolution",
    "SetResolution",
    "CNRes_PGP",
    "HPPrintQuality",
    "LXResolution",
    "BRResolution",
];
/// `kSizeEpsilon` in microns. The paper sizes are rounded to millimeters.
const SIZE_EPSILON_UM: i32 = 500;

/// One `ppd_choice_t`. The names are bytes, as C strings can hold any bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PpdChoice {
    /// `choice`.
    pub choice: Vec<u8>,
    /// `text`: the human readable name, which should be UTF-8.
    pub text: Vec<u8>,
}

/// One `ppd_option_t`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PpdOption {
    /// `defchoice`.
    pub defchoice: Vec<u8>,
    /// `choices`, in order.
    pub choices: Vec<PpdChoice>,
}

impl PpdOption {
    /// `ppdFindChoice(option, name)`: the first choice with `name`. The
    /// comparison ignores ASCII case, as the CUPS function does. This rule is
    /// not in the source tree; it is taken from the CUPS library.
    pub fn find_choice(&self, name: &[u8]) -> Option<&PpdChoice> {
        self.choices
            .iter()
            .find(|choice| choice.choice.eq_ignore_ascii_case(name))
    }
}

/// One `ppd_size_t`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PpdSize {
    /// `name`: the paper size's keyword.
    pub name: Vec<u8>,
    pub width: f32,
    pub length: f32,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
    /// `marked`: the default paper size of the PPD.
    pub marked: bool,
}

/// The parts of the `ppd_file_t` of CUPS that this file reads. The
/// implementation is the CUPS library, and it is supplied by the caller.
pub trait PpdFile {
    /// `ppdFindAttr(ppd, name, nullptr)`. `None` if there is no attribute with
    /// `name`. `Some(None)` if the attribute has no value.
    fn find_attr(&self, name: &str) -> Option<Option<&[u8]>>;
    /// `ppd->color_device`.
    fn color_device(&self) -> bool;
    /// `ppd->sizes` and `ppd->num_sizes`.
    fn sizes(&self) -> &[PpdSize];
    /// `ppdFindOption(ppd, keyword)`.
    fn find_option(&self, keyword: &str) -> Option<&PpdOption>;
    /// `ppdFindMarkedChoice(ppd, keyword)`.
    fn find_marked_choice(&self, keyword: &str) -> Option<&PpdChoice>;
}

/// The CUPS calls that open a PPD file: `ppdOpenFd`, `ppdMarkDefaults` and
/// `cupsMarkOptions`. The caller also does the steps with the temporary file.
pub trait PpdLibrary {
    /// Opens the PPD `printer_capabilities`, marks its defaults, then marks
    /// `options`, the options of the destination, which may be empty. `None`
    /// if the PPD cannot be opened.
    fn open(
        &self,
        printer_capabilities: &[u8],
        options: &[(Vec<u8>, Vec<u8>)],
    ) -> Option<Box<dyn PpdFile>>;
}

/// The CUPS HTTP calls of `HttpConnect2`, `httpConnectEncrypt` and
/// `httpBlocking`. The connection is `Http`, which the caller defines.
pub trait CupsHttp {
    /// The `http_t` connection.
    type Http;
    /// The `http_encryption_t` values.
    type Encryption: Copy;

    /// True if the library has `httpConnect2`. The older CUPS calls are used
    /// otherwise.
    fn has_http_connect2(&self) -> bool;
    /// `httpConnect2(host, port, nullptr, family, encryption, blocking,
    /// msec, nullptr)`.
    fn http_connect2(
        &self,
        host: &[u8],
        port: i32,
        family: i32,
        encryption: Self::Encryption,
        blocking: bool,
        msec: i64,
    ) -> Option<Self::Http>;
    /// `httpConnectEncrypt(host, port, encryption)`.
    fn http_connect_encrypt(
        &self,
        host: &[u8],
        port: i32,
        encryption: Self::Encryption,
    ) -> Option<Self::Http>;
    /// `httpBlocking(http, blocking)`.
    fn http_blocking(&self, http: &mut Self::Http, blocking: bool);
}

/// The color settings that the `Get*ColorSettings` functions set:
/// `color_model_for_black`, `color_model_for_color` and `color_is_default`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorSettings {
    pub color_model_for_black: ColorModel,
    pub color_model_for_color: ColorModel,
    pub color_is_default: bool,
}

impl Default for ColorSettings {
    fn default() -> Self {
        Self {
            color_model_for_black: ColorModel::kUnknownColorModel,
            color_model_for_color: ColorModel::kUnknownColorModel,
            color_is_default: false,
        }
    }
}

/// `EqualsCaseInsensitiveASCII(choice, name)`.
fn equals(choice: &PpdChoice, name: &str) -> bool {
    choice.choice.eq_ignore_ascii_case(name.as_bytes())
}

/// `ppdFindChoice(option, name)` for a name that is a constant.
fn has_choice(option: &PpdOption, name: &str) -> bool {
    option.find_choice(name.as_bytes()).is_some()
}

/// `ppdFindChoice(option, option->defchoice)`.
fn default_choice(option: &PpdOption) -> Option<&PpdChoice> {
    option.find_choice(&option.defchoice)
}

/// The marked choice of `marked_keyword`, or else the default choice of
/// `option`, as the Get*ColorSettings functions find their mode choice.
fn mode_choice<'a>(
    ppd: &'a dyn PpdFile,
    marked_keyword: &str,
    option: &'a PpdOption,
) -> Option<&'a PpdChoice> {
    ppd.find_marked_choice(marked_keyword)
        .or_else(|| default_choice(option))
}

/// `GetCopiesMax`.
fn get_copies_max(ppd: &dyn PpdFile) -> i32 {
    match ppd.find_attr(CUPS_MAX_COPIES) {
        Some(Some(value)) => std::str::from_utf8(value)
            .ok()
            .and_then(string_to_int::<i32>)
            .unwrap_or(DEFAULT_MAX_COPIES),
        _ => DEFAULT_MAX_COPIES,
    }
}

/// `GetDuplexSettings`. Returns the modes and the default mode.
fn get_duplex_settings(ppd: &dyn PpdFile) -> (Vec<DuplexMode>, DuplexMode) {
    let mut duplex_modes = Vec::new();
    let mut duplex_default = DuplexMode::kUnknownDuplexMode;

    let mut duplex_choice = ppd.find_marked_choice(DUPLEX);
    let mut option = ppd.find_option(DUPLEX);
    if option.is_none() {
        option = ppd.find_option(BROTHER_DUPLEX);
    }

    let Some(option) = option else {
        return (duplex_modes, duplex_default);
    };

    if duplex_choice.is_none() {
        duplex_choice = default_choice(option);
    }

    if has_choice(option, DUPLEX_NONE) {
        duplex_modes.push(DuplexMode::kSimplex);
    }
    if has_choice(option, DUPLEX_NO_TUMBLE) {
        duplex_modes.push(DuplexMode::kLongEdge);
    }
    if has_choice(option, DUPLEX_TUMBLE) {
        duplex_modes.push(DuplexMode::kShortEdge);
    }

    let Some(duplex_choice) = duplex_choice else {
        return (duplex_modes, duplex_default);
    };

    if equals(duplex_choice, DUPLEX_NONE) {
        duplex_default = DuplexMode::kSimplex;
    } else if equals(duplex_choice, DUPLEX_TUMBLE) {
        duplex_default = DuplexMode::kShortEdge;
    } else {
        duplex_default = DuplexMode::kLongEdge;
    }
    (duplex_modes, duplex_default)
}

/// `isspace` in the C locale.
fn is_c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// The `%d` of `sscanf`, at `position`: leading white space, an optional sign
/// and at least one digit. The value is computed as `long` and cut to `int`,
/// as glibc does. Returns the value and the position after it.
fn scan_int(input: &[u8], position: usize) -> Option<(i32, usize)> {
    let mut pos = position;
    while input.get(pos).is_some_and(|&b| is_c_space(b)) {
        pos += 1;
    }
    let mut negative = false;
    match input.get(pos) {
        Some(b'-') => {
            negative = true;
            pos += 1;
        }
        Some(b'+') => pos += 1,
        _ => {}
    }
    let digits_start = pos;
    let mut value: i64 = 0;
    while let Some(&byte) = input.get(pos) {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(byte - b'0'));
        pos += 1;
    }
    if pos == digits_start {
        return None;
    }
    let value = if negative { -value } else { value };
    Some((value as i32, pos))
}

/// Matches the literal `text` at `position` and returns the position after it.
fn scan_literal(input: &[u8], position: usize, text: &[u8]) -> Option<usize> {
    let end = position.checked_add(text.len())?;
    (input.get(position..end)? == text).then_some(end)
}

/// `sscanf(input, "%dx%ddpi%n")`: returns the two numbers and the position after
/// "dpi", if the whole pattern matches.
fn scan_xy_dpi(input: &[u8]) -> Option<(i32, i32, usize)> {
    let (x, after_x) = scan_int(input, 0)?;
    let after_x = scan_literal(input, after_x, b"x")?;
    let (y, after_y) = scan_int(input, after_x)?;
    let after_y = scan_literal(input, after_y, b"dpi")?;
    Some((x, y, after_y))
}

/// `ParseResolutionString`: `"600dpi"` or `"600x300dpi"`. The text must be
/// whole. Returns `None` for a bad or non-positive resolution.
fn parse_resolution_string(input: &[u8]) -> Option<Size> {
    // A C string ends at its first NUL byte.
    let input = input.split(|&byte| byte == 0).next().unwrap_or(&[]);
    let len = input.len();
    if len == 0 {
        // "Bad PPD resolution choice: null string"
        return None;
    }

    // `n` in C is the number of bytes that `sscanf()` read. The first pattern
    // is "%ddpi%n". If it does not cover the whole text, the second pattern
    // "%dx%ddpi%n" is tried. Its `n` is 0 unless it matched.
    let first = scan_int(input, 0).and_then(|(x, after)| {
        let after = scan_literal(input, after, b"dpi")?;
        Some((x, after))
    });
    let (dpi_x, dpi_y) = match first {
        Some((x, after)) if after == len => (x, x),
        _ => {
            let (x, y, after) = scan_xy_dpi(input)?;
            if after != len {
                // "Bad PPD resolution choice"
                return None;
            }
            (x, y)
        }
    };
    if dpi_x <= 0 || dpi_y <= 0 {
        // "Invalid PPD resolution dimensions"
        return None;
    }
    Some(Size::new(dpi_x, dpi_y))
}

/// `GetResolutionSettings`. Returns the resolutions and the default one.
fn get_resolution_settings(ppd: &dyn PpdFile) -> (Vec<Size>, Size) {
    let mut res = None;
    for res_name in RESOLUTIONS {
        res = ppd.find_option(res_name);
        if res.is_some() {
            break;
        }
    }

    // Some printers, such as Generic-CUPS-BRF-Printer, do not specify a
    // resolution in their ppd file. Provide a default DPI if no valid DPI is
    // found.
    let default_missing_dpi = Size::new(K_DEFAULT_PDF_DPI, K_DEFAULT_PDF_DPI);

    let mut dpis = Vec::new();
    let mut default_dpi = Size::default();
    if let Some(res) = res {
        for choice in &res.choices {
            let Some(parsed_size) = parse_resolution_string(&choice.choice) else {
                continue;
            };
            dpis.push(parsed_size);
            if choice.choice == res.defchoice {
                default_dpi = parsed_size;
            }
        }
    } else {
        // If there is no resolution option, then check for a standalone
        // DefaultResolution.
        if let Some(attr) = ppd.find_attr(DEFAULT_RESOLUTION) {
            // CHECK(attr->value)
            let Some(value) = attr else {
                panic!("CHECK(attr->value) failed");
            };
            if let Some(parsed_size) = parse_resolution_string(value) {
                dpis.push(parsed_size);
                default_dpi = parsed_size;
            }
        }
    }

    if dpis.is_empty() {
        dpis.push(default_missing_dpi);
        default_dpi = default_missing_dpi;
    }
    (dpis, default_dpi)
}

/// `GetBasicColorModelSettings`.
fn get_basic_color_model_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_model) = ppd.find_option(K_CUPS_COLOR_MODEL) else {
        return false;
    };

    if has_choice(color_model, K_BLACK) {
        out.color_model_for_black = ColorModel::kBlack;
    } else if has_choice(color_model, K_GRAY) {
        out.color_model_for_black = ColorModel::kGray;
    } else if has_choice(color_model, K_GRAYSCALE) {
        out.color_model_for_black = ColorModel::kGrayscale;
    }

    if has_choice(color_model, K_COLOR) {
        out.color_model_for_color = ColorModel::kColor;
    } else if has_choice(color_model, K_CMYK) {
        out.color_model_for_color = ColorModel::kCMYK;
    } else if has_choice(color_model, K_RGB) {
        out.color_model_for_color = ColorModel::kRGB;
    } else if has_choice(color_model, K_RGBA) {
        out.color_model_for_color = ColorModel::kRGBA;
    } else if has_choice(color_model, K_RGB16) {
        out.color_model_for_color = ColorModel::kRGB16;
    } else if has_choice(color_model, K_CMY) {
        out.color_model_for_color = ColorModel::kCMY;
    } else if has_choice(color_model, K_KCMY) {
        out.color_model_for_color = ColorModel::kKCMY;
    } else if has_choice(color_model, K_CMY_K) {
        out.color_model_for_color = ColorModel::kCMYPlusK;
    }

    if let Some(marked_choice) = mode_choice(ppd, K_CUPS_COLOR_MODEL, color_model) {
        out.color_is_default = !equals(marked_choice, K_BLACK)
            && !equals(marked_choice, K_GRAY)
            && !equals(marked_choice, K_GRAYSCALE);
    }
    true
}

/// `GetPrintOutModeColorSettings`.
fn get_print_out_mode_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(printout_mode) = ppd.find_option(K_CUPS_PRINTOUT_MODE) else {
        return false;
    };

    out.color_model_for_color = ColorModel::kPrintoutModeNormal;
    out.color_model_for_black = ColorModel::kPrintoutModeNormal;

    // Check to see if NORMAL_GRAY value is supported by PrintoutMode. If
    // NORMAL_GRAY is not supported, NORMAL value is used to represent
    // grayscale. If NORMAL_GRAY is supported, NORMAL is used to represent
    // color.
    if has_choice(printout_mode, K_NORMAL_GRAY) {
        out.color_model_for_black = ColorModel::kPrintoutModeNormalGray;
    }

    // Get the default marked choice to identify the default color setting
    // value.
    if let Some(printout_mode_choice) = mode_choice(ppd, K_CUPS_PRINTOUT_MODE, printout_mode) {
        if equals(printout_mode_choice, K_NORMAL_GRAY)
            || equals(printout_mode_choice, K_HIGH_GRAY)
            || equals(printout_mode_choice, K_DRAFT_GRAY)
        {
            out.color_model_for_black = ColorModel::kPrintoutModeNormalGray;
            out.color_is_default = false;
        }
    }
    true
}

/// `GetColorModeSettings`. Samsung printers use the "ColorMode" attribute.
fn get_color_mode_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_COLOR_MODE) else {
        return false;
    };

    if has_choice(color_mode_option, K_COLOR) || has_choice(color_mode_option, K_SAMSUNG_COLOR_TRUE)
    {
        out.color_model_for_color = ColorModel::kColorModeColor;
    }

    if has_choice(color_mode_option, K_MONOCHROME)
        || has_choice(color_mode_option, K_SAMSUNG_COLOR_FALSE)
    {
        out.color_model_for_black = ColorModel::kColorModeMonochrome;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_COLOR_MODE, color_mode_option) {
        out.color_is_default =
            equals(mode_choice, K_COLOR) || equals(mode_choice, K_SAMSUNG_COLOR_TRUE);
    }
    true
}

/// `GetBrotherColorSettings`. Some Brother printers use "BRMonoColor", and
/// some use "BRPrintQuality".
fn get_brother_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let mut color_mode_option = ppd.find_option(K_CUPS_BROTHER_MONO_COLOR);
    if color_mode_option.is_none() {
        color_mode_option = ppd.find_option(K_CUPS_BROTHER_PRINT_QUALITY);
    }
    let Some(color_mode_option) = color_mode_option else {
        return false;
    };

    if has_choice(color_mode_option, K_FULL_COLOR) {
        out.color_model_for_color = ColorModel::kBrotherCUPSColor;
    } else if has_choice(color_mode_option, K_COLOR) {
        out.color_model_for_color = ColorModel::kBrotherBRScript3Color;
    }

    if has_choice(color_mode_option, K_MONO) {
        out.color_model_for_black = ColorModel::kBrotherCUPSMono;
    } else if has_choice(color_mode_option, K_BLACK) {
        out.color_model_for_black = ColorModel::kBrotherBRScript3Black;
    }

    // The marked choice is looked up with the color mode keyword, not with the
    // keyword of the option above.
    if let Some(marked_choice) = mode_choice(ppd, K_CUPS_COLOR_MODE, color_mode_option) {
        out.color_is_default = !equals(marked_choice, K_BLACK) && !equals(marked_choice, K_MONO);
    }
    true
}

/// `GetHPColorSettings`. Some HP printers use "Color/Color Model".
fn get_hp_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_COLOR) else {
        return false;
    };

    if has_choice(color_mode_option, K_COLOR) {
        out.color_model_for_color = ColorModel::kHPColorColor;
    }
    if has_choice(color_mode_option, K_BLACK) {
        out.color_model_for_black = ColorModel::kHPColorBlack;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_COLOR_MODE, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_COLOR);
    }
    true
}

/// `GetHPColorModeSettings`. Some HP printers use "HPColorMode/Mode".
fn get_hp_color_mode_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_HP_COLOR_MODE) else {
        return false;
    };

    if has_choice(color_mode_option, K_HP_COLOR_PRINT) {
        out.color_model_for_color = ColorModel::kHPColorColor;
    }
    if has_choice(color_mode_option, K_HP_GRAYSCALE_PRINT) {
        out.color_model_for_black = ColorModel::kHPColorBlack;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_HP_COLOR_MODE, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_HP_COLOR_PRINT);
    }
    true
}

/// `GetHpPjlColorAsGrayModeSettings`. Some HP printers use
/// "HPPJLColorAsGray".
fn get_hp_pjl_color_as_gray_mode_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_HP_PJL_COLOR_AS_GRAY) else {
        return false;
    };

    if has_choice(color_mode_option, K_HP_PJL_COLOR_AS_GRAY_YES) {
        out.color_model_for_black = ColorModel::kHpPjlColorAsGrayYes;
    }

    if has_choice(color_mode_option, K_HP_PJL_COLOR_AS_GRAY_NO) {
        out.color_model_for_color = ColorModel::kHpPjlColorAsGrayNo;
    }

    if let Some(marked_choice) = mode_choice(ppd, K_CUPS_HP_PJL_COLOR_AS_GRAY, color_mode_option) {
        out.color_is_default = equals(marked_choice, K_HP_PJL_COLOR_AS_GRAY_NO);
    }
    true
}

/// `GetCanonCNColorModeSettings`. Some Canon printers use "CNColorMode".
fn get_canon_cn_color_mode_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_CANON_CN_COLOR_MODE) else {
        return false;
    };

    if has_choice(color_mode_option, K_COLOR) {
        out.color_model_for_color = ColorModel::kCanonCNColorModeColor;
    }

    if has_choice(color_mode_option, K_MONO) {
        out.color_model_for_black = ColorModel::kCanonCNColorModeMono;
    }

    if let Some(marked_choice) = mode_choice(ppd, K_CUPS_CANON_CN_COLOR_MODE, color_mode_option) {
        out.color_is_default = equals(marked_choice, K_COLOR);
    }
    true
}

/// `GetCanonCNIJGrayscaleSettings`. Some Canon printers use "CNIJGrayScale".
fn get_canon_cnij_grayscale_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_CANON_CNIJ_GRAY_SCALE) else {
        return false;
    };

    if has_choice(color_mode_option, K_ZERO) {
        out.color_model_for_color = ColorModel::kCanonCNIJGrayScaleZero;
    }
    if has_choice(color_mode_option, K_ONE) {
        out.color_model_for_black = ColorModel::kCanonCNIJGrayScaleOne;
    }

    if let Some(marked_choice) = ppd.find_marked_choice(K_CUPS_CANON_CNIJ_GRAY_SCALE) {
        out.color_is_default = !equals(marked_choice, K_ONE);
    }
    true
}

/// `GetEpsonInkSettings`. Epson printers use "Ink".
fn get_epson_ink_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_EPSON_INK) else {
        return false;
    };

    if has_choice(color_mode_option, K_EPSON_COLOR) {
        out.color_model_for_color = ColorModel::kEpsonInkColor;
    }
    if has_choice(color_mode_option, K_EPSON_MONO) {
        out.color_model_for_black = ColorModel::kEpsonInkMono;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_EPSON_INK, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_COLOR);
    }
    true
}

/// `GetKonicaMinoltaSelectColorSettings`.
fn get_konica_minolta_select_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_KONICA_MINOLTA_SELECT_COLOR) else {
        return false;
    };

    if has_choice(color_mode_option, K_COLOR) {
        out.color_model_for_color = ColorModel::kColor;
    }
    if has_choice(color_mode_option, K_GRAYSCALE) {
        out.color_model_for_black = ColorModel::kGrayscale;
    }

    if let Some(mode_choice) =
        mode_choice(ppd, K_CUPS_KONICA_MINOLTA_SELECT_COLOR, color_mode_option)
    {
        out.color_is_default = equals(mode_choice, K_COLOR);
    }
    true
}

/// `GetLexmarkBLWSettings`. Lexmark printers use "BLW".
fn get_lexmark_blw_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_LEXMARK_BLW) else {
        return false;
    };

    if has_choice(color_mode_option, K_LEXMARK_BLW_FALSE) {
        out.color_model_for_color = ColorModel::kColor;
    }
    if has_choice(color_mode_option, K_LEXMARK_BLW_TRUE) {
        out.color_model_for_black = ColorModel::kGray;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_LEXMARK_BLW, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_COLOR);
    }
    true
}

/// `GetOkiSettings`. Oki printers use "OKControl".
fn get_oki_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_OKI_CONTROL) else {
        return false;
    };

    if has_choice(color_mode_option, K_AUTO) {
        out.color_model_for_color = ColorModel::kOkiOKControlColor;
    }
    if has_choice(color_mode_option, K_GRAY) {
        out.color_model_for_black = ColorModel::kOkiOKControlGray;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_OKI_CONTROL, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_AUTO);
    }
    true
}

/// `GetSharpARCModeSettings`. Sharp printers use "ARCMode".
fn get_sharp_arc_mode_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_SHARP_ARC_MODE) else {
        return false;
    };

    if has_choice(color_mode_option, K_SHARP_CM_COLOR) {
        out.color_model_for_color = ColorModel::kSharpARCModeCMColor;
    }
    if has_choice(color_mode_option, K_SHARP_CMBW) {
        out.color_model_for_black = ColorModel::kSharpARCModeCMBW;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_SHARP_ARC_MODE, color_mode_option) {
        // Many Sharp printers use "CMAuto" as the default color mode.
        out.color_is_default = !equals(mode_choice, K_SHARP_CMBW);
    }
    true
}

/// `GetXeroxColorSettings`. Some Xerox printers use "XRXColor".
fn get_xerox_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_XEROX_XRX_COLOR) else {
        return false;
    };

    if has_choice(color_mode_option, K_XEROX_AUTOMATIC) {
        out.color_model_for_color = ColorModel::kXeroxXRXColorAutomatic;
    }
    if has_choice(color_mode_option, K_XEROX_BW) {
        out.color_model_for_black = ColorModel::kXeroxXRXColorBW;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_XEROX_XRX_COLOR, color_mode_option) {
        // Many Xerox printers use "Automatic" as the default color mode.
        out.color_is_default = !equals(mode_choice, K_XEROX_BW);
    }
    true
}

/// `GetXeroxOutputColorSettings`. Some Xerox printers use "XROutputColor".
fn get_xerox_output_color_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_XEROX_XR_OUTPUT_COLOR) else {
        return false;
    };

    if has_choice(color_mode_option, K_PRINT_AS_COLOR) {
        out.color_model_for_color = ColorModel::kXeroxXROutputColorPrintAsColor;
    }
    if has_choice(color_mode_option, K_PRINT_AS_GRAYSCALE) {
        out.color_model_for_black = ColorModel::kXeroxXROutputColorPrintAsGrayscale;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_XEROX_XR_OUTPUT_COLOR, color_mode_option) {
        out.color_is_default = equals(mode_choice, K_PRINT_AS_COLOR);
    }
    true
}

/// `GetProcessColorModelSettings`. Canon printers use "ProcessColorModel".
fn get_process_color_model_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let Some(color_mode_option) = ppd.find_option(K_CUPS_PROCESS_COLOR_MODEL) else {
        return false;
    };

    if has_choice(color_mode_option, K_RGB) {
        out.color_model_for_color = ColorModel::kProcessColorModelRGB;
    } else if has_choice(color_mode_option, K_CMYK) {
        out.color_model_for_color = ColorModel::kProcessColorModelCMYK;
    }

    if has_choice(color_mode_option, K_GREYSCALE) {
        out.color_model_for_black = ColorModel::kProcessColorModelGreyscale;
    }

    if let Some(mode_choice) = mode_choice(ppd, K_CUPS_PROCESS_COLOR_MODEL, color_mode_option) {
        out.color_is_default = !equals(mode_choice, K_GREYSCALE);
    }
    true
}

/// `GetColorModelSettings`. Returns the color settings in `out`, and whether
/// the device is a color device. Returns false when no option tells the
/// color model. Each function is tried in order until one succeeds.
fn get_color_model_settings(ppd: &dyn PpdFile, out: &mut ColorSettings) -> bool {
    let mut is_color_device = false;
    if matches!(ppd.find_attr(COLOR_DEVICE), Some(Some(_))) {
        is_color_device = ppd.color_device();
    }

    out.color_is_default = is_color_device;
    (is_color_device && get_basic_color_model_settings(ppd, out))
        || get_print_out_mode_color_settings(ppd, out)
        || get_color_mode_settings(ppd, out)
        || get_hp_color_settings(ppd, out)
        || get_hp_color_mode_settings(ppd, out)
        || get_hp_pjl_color_as_gray_mode_settings(ppd, out)
        || get_brother_color_settings(ppd, out)
        || get_canon_cn_color_mode_settings(ppd, out)
        || get_canon_cnij_grayscale_settings(ppd, out)
        || get_epson_ink_settings(ppd, out)
        || get_konica_minolta_select_color_settings(ppd, out)
        || get_lexmark_blw_settings(ppd, out)
        || get_oki_settings(ppd, out)
        || get_sharp_arc_mode_settings(ppd, out)
        || get_xerox_color_settings(ppd, out)
        || get_xerox_output_color_settings(ppd, out)
        || get_process_color_model_settings(ppd, out)
}

/// `HttpConnectionCUPS`: a wrapper around the `http_t` connection, which is
/// `None` when no connection was made.
pub struct HttpConnectionCUPS<C: CupsHttp> {
    http: Option<C::Http>,
}

impl<C: CupsHttp> HttpConnectionCUPS<C> {
    /// `HttpConnectionCUPS(const GURL&, encryption, blocking)`. An empty URL
    /// connects to nothing. A URL without a port uses port 631.
    pub fn new(
        library: &C,
        print_server_url: &GURL,
        encryption: C::Encryption,
        blocking: bool,
    ) -> Self {
        // If we have an empty url, use default print server.
        if print_server_url.is_empty() {
            return Self { http: None };
        }

        let mut port = print_server_url.int_port();
        if port == PORT_UNSPECIFIED {
            port = DEFAULT_IPP_SERVER_PORT;
        }

        let http = http_connect2(
            library,
            &print_server_url.get_host(),
            port,
            encryption,
            blocking,
        );
        Self { http }
    }

    /// `http()`: the connection, or `None`.
    pub fn http(&self) -> Option<&C::Http> {
        self.http.as_ref()
    }
}

/// `ParsePpdCapabilities`. Parses the PPD `printer_capabilities` into
/// `printer_info`, as the printer's semantic capabilities and defaults.
/// `dest` holds the options of the destination, if any. `locale` gives the
/// default paper size. Returns false if the PPD cannot be opened, or if it
/// lists no paper size at all. `printer_info` is set only on success.
pub fn parse_ppd_capabilities(
    library: &dyn PpdLibrary,
    dest: Option<&[(Vec<u8>, Vec<u8>)]>,
    locale: &str,
    printer_capabilities: &[u8],
    paper_sizes: &dyn LocalePaperSizes,
    printer_info: &mut PrinterSemanticCapsAndDefaults,
) -> bool {
    let options = dest.unwrap_or(&[]);
    let Some(ppd) = library.open(printer_capabilities, options) else {
        return false;
    };
    let ppd: &dyn PpdFile = ppd.as_ref();

    let mut caps = PrinterSemanticCapsAndDefaults {
        collate_capable: true,
        collate_default: true,
        ..PrinterSemanticCapsAndDefaults::default()
    };
    caps.copies_max = get_copies_max(ppd);

    (caps.duplex_modes, caps.duplex_default) = get_duplex_settings(ppd);
    (caps.dpis, caps.default_dpi) = get_resolution_settings(ppd);

    let mut colors = ColorSettings::default();
    // The C++ only logs the result, "Unknown printer color model".
    get_color_model_settings(ppd, &mut colors);

    let cm_black = colors.color_model_for_black;
    let cm_color = colors.color_model_for_color;
    caps.color_changeable = cm_color != ColorModel::kUnknownColorModel
        && cm_black != ColorModel::kUnknownColorModel
        && cm_color != cm_black;
    caps.color_default = colors.color_is_default;
    caps.color_model = cm_color;
    caps.bw_model = cm_black;

    let sizes = ppd.sizes();
    if !sizes.is_empty() {
        let paper_option = ppd.find_option(PAGE_SIZE);
        let mut is_default_found = false;
        for size in sizes {
            let paper_size_um = Size::new(
                convert_unit(size.width, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
                convert_unit(size.length, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
            );
            if paper_size_um.is_empty() {
                continue;
            }

            let mut display_name = String::new();
            if let Some(option) = paper_option {
                if let Some(paper_choice) = option.find_choice(&size.name) {
                    // Human readable paper name should be UTF-8 encoded, but some
                    // PPDs do not follow this standard.
                    if is_string_utf8(&paper_choice.text) {
                        display_name = String::from_utf8_lossy(&paper_choice.text).into_owned();
                    }
                }
            }

            let printable_area_left_um =
                convert_unit(size.left, K_POINTS_PER_INCH, K_MICRONS_PER_INCH);
            let printable_area_bottom_um =
                convert_unit(size.bottom, K_POINTS_PER_INCH, K_MICRONS_PER_INCH);
            // `size.right` is the horizontal distance from the left of the paper
            // to the right of the printable area.
            let printable_area_right_um =
                convert_unit(size.right, K_POINTS_PER_INCH, K_MICRONS_PER_INCH);
            // `size.top` is the vertical distance from the bottom of the paper to
            // the top of the printable area.
            let printable_area_top_um =
                convert_unit(size.top, K_POINTS_PER_INCH, K_MICRONS_PER_INCH);

            let mut printable_area_um = Rect::from_xywh(
                printable_area_left_um,
                printable_area_bottom_um,
                printable_area_right_um.wrapping_sub(printable_area_left_um),
                printable_area_top_um.wrapping_sub(printable_area_bottom_um),
            );

            // Default to the paper size if printable area is empty. Some drivers
            // have a printable area that goes out of bounds of the paper size. In
            // those cases, set the printable area to be the size. (See
            // crbug.com/1412305.)
            let size_um_rect = Rect::from_size(paper_size_um);
            if printable_area_um.is_empty() || !size_um_rect.contains_rect(&printable_area_um) {
                printable_area_um = size_um_rect;
            }

            let vendor_id = String::from_utf8_lossy(&size.name).into_owned();
            let paper = Paper::with_printable_area(
                &display_name,
                &vendor_id,
                paper_size_um,
                printable_area_um,
            );

            caps.papers.push(paper.clone());
            if size.marked {
                caps.default_paper = paper;
                is_default_found = true;
            }
        }

        if !is_default_found {
            let locale_paper_um = get_default_paper_size_from_locale_microns(locale, paper_sizes);
            for paper in &caps.papers {
                // Set epsilon to 500 microns to allow tolerance of rounded paper
                // sizes. While the above utility function returns paper sizes in
                // microns, they are still rounded to the nearest millimeter.
                if sizes_equal_within_epsilon(paper.size_um(), locale_paper_um, SIZE_EPSILON_UM) {
                    caps.default_paper = paper.clone();
                    is_default_found = true;
                    break;
                }
            }

            // If no default was set in the PPD or if the locale default is not
            // within the printer's capabilities, select the first on the list if
            // possible.
            if !is_default_found {
                let Some(first) = caps.papers.first().cloned() else {
                    return false;
                };
                caps.default_paper = first;
            }
        }
    }

    *printer_info = caps;
    true
}

/// `HttpConnect2`. Connects to the print server `host` on `port`. The Linux
/// branch is ported: `httpConnect2` when the library has it, else
/// `httpConnectEncrypt` followed by `httpBlocking`. The timeout is
/// [`CUPS_TIMEOUT_MS`]. Returns `None` if the connection fails.
pub fn http_connect2<C: CupsHttp>(
    library: &C,
    host: &[u8],
    port: i32,
    encryption: C::Encryption,
    blocking: bool,
) -> Option<C::Http> {
    let mut http = if library.has_http_connect2() {
        library.http_connect2(host, port, AF_UNSPEC, encryption, blocking, CUPS_TIMEOUT_MS)
    } else {
        // Continue to use deprecated CUPS calls because older Linux
        // distribution such as RHEL/CentOS 7 are shipped with CUPS 1.6.
        library.http_connect_encrypt(host, port, encryption)
    };

    // "CP_CUPS: Failed connecting to print server"
    let connection = http.as_mut()?;

    if !library.has_http_connect2() {
        library.http_blocking(connection, blocking);
    }
    http
}

#[cfg(test)]
#[path = "cups_helper_tests.rs"]
mod tests;
