// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/accessibility/ax_mode.h` and `ax_mode.cc`: the set of accessibility
//! features that are switched on, as two bit fields. `flags` adds features,
//! and `filter_flags` removes information for performance.

use std::fmt;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// `ui::AXMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AXMode {
    flags: u32,
    filter_flags: u32,
}

impl AXMode {
    /// No modes set (default).
    pub const NONE: u32 = 0;
    pub const FIRST_MODE_FLAG: u32 = 1 << 0;
    /// Native accessibility APIs are enabled. This indicates that a third-party
    /// client is reading Chrome through the platform APIs.
    pub const NATIVE_APIS: u32 = 1 << 0;
    /// The renderer generates a tree with basic information about all nodes.
    /// This is the minimum for web contents to be accessible.
    pub const WEB_CONTENTS: u32 = 1 << 1;
    /// The tree contains inline text boxes, for line and word boundaries.
    pub const INLINE_TEXT_BOXES: u32 = 1 << 2;
    /// The tree contains extra attributes that screen readers need.
    pub const EXTENDED_PROPERTIES: u32 = 1 << 3;
    /// The tree contains all the HTML attributes of web content nodes.
    pub const HTML: u32 = 1 << 4;
    /// The tree contains some metadata from the HTML head, in the tree data.
    pub const HTML_METADATA: u32 = 1 << 5;
    /// The tree contains automatic image annotations.
    pub const LABEL_IMAGES: u32 = 1 << 6;
    /// The tree contains enough information to export an accessible PDF.
    pub const PDF_PRINTING: u32 = 1 << 7;
    /// A meta-flag, set only together with other flags, that says the bundle
    /// comes from an interaction with the platform's accessibility integration.
    pub const FROM_PLATFORM: u32 = 1 << 8;
    /// The tree contains content that only screen readers need.
    pub const SCREEN_READER: u32 = 1 << 9;
    /// The web contents are adapted for a native UI wrapper.
    pub const NATIVE_ADAPTED_WEB_CONTENTS: u32 = 1 << 10;
    pub const LAST_MODE_FLAG: u32 = 1 << 10;

    /// Filter flags, which are subtractive.
    pub const FILTER_FIRST_FLAG: u32 = 1 << 0;
    /// Keeps only the forms and labels that password managers need.
    pub const FORMS_AND_LABELS_ONLY: u32 = 1 << 0;
    /// Keeps only the nodes that are on screen.
    pub const ON_SCREEN_ONLY: u32 = 1 << 1;
    pub const FILTER_LAST_FLAG: u32 = 1 << 1;

    /// `AXMode(uint32_t flags)`.
    pub const fn from_flags(flags: u32) -> Self {
        Self {
            flags,
            filter_flags: Self::NONE,
        }
    }

    /// `AXMode(uint32_t flags, uint32_t filter_flags)`.
    pub const fn with_filter_flags(flags: u32, filter_flags: u32) -> Self {
        Self {
            flags,
            filter_flags,
        }
    }

    /// `AXMode::has_mode`: true if every bit of `flag` is set.
    pub const fn has_mode(&self, flag: u32) -> bool {
        (self.flags & flag) == flag
    }

    /// `AXMode::set_mode`: sets or clears the bits of `flag`.
    pub fn set_mode(&mut self, flag: u32, value: bool) {
        self.flags = if value {
            self.flags | flag
        } else {
            self.flags & !flag
        };
    }

    /// `AXMode::flags`.
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// `AXMode::filter_flags`.
    pub const fn filter_flags(&self) -> u32 {
        self.filter_flags
    }

    /// `AXMode::is_mode_off`: true if no flag of either kind is set.
    pub const fn is_mode_off(&self) -> bool {
        self.flags == 0 && self.filter_flags == 0
    }

    /// `AXMode::HasFilterFlags`: true if every bit of `filter_flag` is set.
    pub const fn has_filter_flags(&self, filter_flag: u32) -> bool {
        (self.filter_flags & filter_flag) == filter_flag
    }

    /// `AXMode::SetFilterFlags`: sets or clears the bits of `filter_flag`.
    pub fn set_filter_flags(&mut self, filter_flag: u32, value: bool) {
        self.filter_flags = if value {
            self.filter_flags | filter_flag
        } else {
            self.filter_flags & !filter_flag
        };
    }
}

impl BitOrAssign for AXMode {
    fn bitor_assign(&mut self, rhs: Self) {
        self.flags |= rhs.flags;
        self.filter_flags |= rhs.filter_flags;
    }
}

impl BitAndAssign for AXMode {
    fn bitand_assign(&mut self, rhs: Self) {
        self.flags &= rhs.flags;
        self.filter_flags &= rhs.filter_flags;
    }
}

impl Not for AXMode {
    type Output = AXMode;

    fn not(self) -> AXMode {
        AXMode::with_filter_flags(!self.flags, !self.filter_flags)
    }
}

impl BitOr for AXMode {
    type Output = AXMode;

    fn bitor(self, rhs: AXMode) -> AXMode {
        AXMode::with_filter_flags(self.flags | rhs.flags, self.filter_flags | rhs.filter_flags)
    }
}

impl BitAnd for AXMode {
    type Output = AXMode;

    fn bitand(self, rhs: AXMode) -> AXMode {
        AXMode::with_filter_flags(self.flags & rhs.flags, self.filter_flags & rhs.filter_flags)
    }
}

/// The names that `AXMode::ToString` writes for the mode flags, in bit order.
/// The names are the C++ constant names.
const MODE_FLAG_NAMES: [(u32, &str); 11] = [
    (AXMode::NATIVE_APIS, "kNativeAPIs"),
    (AXMode::WEB_CONTENTS, "kWebContents"),
    (AXMode::INLINE_TEXT_BOXES, "kInlineTextBoxes"),
    (AXMode::EXTENDED_PROPERTIES, "kExtendedProperties"),
    (AXMode::HTML, "kHTML"),
    (AXMode::HTML_METADATA, "kHTMLMetadata"),
    (AXMode::LABEL_IMAGES, "kLabelImages"),
    (AXMode::PDF_PRINTING, "kPDFPrinting"),
    (AXMode::FROM_PLATFORM, "kFromPlatform"),
    (AXMode::SCREEN_READER, "kScreenReader"),
    (
        AXMode::NATIVE_ADAPTED_WEB_CONTENTS,
        "kNativeAdaptedWebContents",
    ),
];

/// The names that `AXMode::ToString` writes for the filter flags, in bit order.
const FILTER_FLAG_NAMES: [(u32, &str); 2] = [
    (AXMode::FORMS_AND_LABELS_ONLY, "kFormsAndLabelsOnly"),
    (AXMode::ON_SCREEN_ONLY, "kOnScreenOnly"),
];

/// `AXMode::ToString` and `operator<<`: the names of the set flags, joined by
/// " | ". Mode flags come first, then filter flags.
impl fmt::Display for AXMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut tokens: Vec<&str> = Vec::new();
        for (flag, name) in MODE_FLAG_NAMES {
            if self.has_mode(flag) {
                tokens.push(name);
            }
        }
        for (flag, name) in FILTER_FLAG_NAMES {
            if self.has_filter_flags(flag) {
                tokens.push(name);
            }
        }
        f.write_str(&tokens.join(" | "))
    }
}

/// `ui::AXMode::ModeFlagHistogramValue`. The values are written to logs, so do
/// not renumber them. New entries go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ModeFlagHistogramValue {
    NativeApis = 0,
    WebContents = 1,
    InlineTextBoxes = 2,
    ExtendedProperties = 3,
    Html = 4,
    HtmlMetadata = 5,
    LabelImages = 6,
    Pdf = 7,
    /// Deprecated.
    PdfOcr = 8,
    /// Deprecated.
    AnnotateMainNode = 9,
    FromPlatform = 10,
    ScreenReader = 11,
    NativeAdaptedWebContents = 12,
    /// The last value. It is not a flag.
    Max = 13,
}

/// `ui::AXMode::BundleHistogramValue`. The values are written to logs, so do
/// not renumber them.
///
/// The C++ `kMaxValue` has the same value as `kFormControls`. Rust does not
/// allow two variants with one value, so it is [`BUNDLE_HISTOGRAM_MAX_VALUE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BundleHistogramValue {
    /// A catch-all for modes that do not match a named set.
    Unnamed = 0,
    Basic = 1,
    WebContentsOnly = 2,
    Complete = 3,
    CompleteNoHtml = 4,
    FormControls = 5,
}

/// `ui::AXMode::BundleHistogramValue::kMaxValue`.
pub const BUNDLE_HISTOGRAM_MAX_VALUE: i32 = 5;

/// Used when an AT that only requires basic information, such as a dictation
/// tool, is present.
pub const AX_MODE_BASIC: AXMode = AXMode::from_flags(AXMode::NATIVE_APIS | AXMode::WEB_CONTENTS);

/// Used when complete access is wanted but no third-party AT is present.
pub const AX_MODE_WEB_CONTENTS_ONLY: AXMode = AXMode::from_flags(
    AXMode::WEB_CONTENTS | AXMode::INLINE_TEXT_BOXES | AXMode::EXTENDED_PROPERTIES,
);

/// Used when an AT that requires full access, such as a screen reader, is
/// present.
pub const AX_MODE_COMPLETE: AXMode = AXMode::from_flags(
    AXMode::NATIVE_APIS
        | AXMode::WEB_CONTENTS
        | AXMode::INLINE_TEXT_BOXES
        | AXMode::EXTENDED_PROPERTIES,
);

/// Used for the DOM Inspector.
pub const AX_MODE_INSPECTOR: AXMode = AXMode::from_flags(
    AXMode::WEB_CONTENTS
        | AXMode::INLINE_TEXT_BOXES
        | AXMode::EXTENDED_PROPERTIES
        | AXMode::SCREEN_READER,
);

/// The default for tests. It builds the whole tree, while API consumers without
/// a screen reader get an optimised tree.
pub const AX_MODE_DEFAULT_FOR_TESTS: AXMode = AXMode::from_flags(
    AXMode::NATIVE_APIS
        | AXMode::WEB_CONTENTS
        | AXMode::INLINE_TEXT_BOXES
        | AXMode::EXTENDED_PROPERTIES
        | AXMode::HTML
        | AXMode::SCREEN_READER,
);

/// Used when tools that only need autofill are present.
pub const AX_MODE_FORM_CONTROLS: AXMode = AXMode::with_filter_flags(
    AXMode::NATIVE_APIS | AXMode::WEB_CONTENTS,
    AXMode::FORMS_AND_LABELS_ONLY,
);

/// Used for on-screen mode, which is guarded by a feature flag in C++. A new
/// named set like this needs an entry in [`BundleHistogramValue`].
pub const AX_MODE_ON_SCREEN: AXMode = AXMode::with_filter_flags(
    AXMode::NATIVE_APIS
        | AXMode::WEB_CONTENTS
        | AXMode::INLINE_TEXT_BOXES
        | AXMode::EXTENDED_PROPERTIES,
    AXMode::ON_SCREEN_ONLY,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_mode() {
        assert!(!AXMode::default().has_mode(AXMode::NATIVE_APIS));
        assert!(AXMode::from_flags(AXMode::NATIVE_APIS).has_mode(AXMode::NATIVE_APIS));
        assert!(AX_MODE_BASIC.has_mode(AX_MODE_BASIC.flags()));
        assert!(AX_MODE_BASIC.has_mode(AXMode::NATIVE_APIS));
        assert!(AX_MODE_COMPLETE.has_mode(AX_MODE_BASIC.flags()));
    }

    #[test]
    fn set_mode() {
        let mut mode = AXMode::default();
        mode.set_mode(AXMode::NATIVE_APIS, true);
        assert_eq!(mode, AXMode::from_flags(AXMode::NATIVE_APIS));
        mode.set_mode(AXMode::NATIVE_APIS, true);
        assert_eq!(mode, AXMode::from_flags(AXMode::NATIVE_APIS));
        mode.set_mode(AXMode::NATIVE_APIS, false);
        assert_eq!(mode, AXMode::default());
        mode.set_mode(AX_MODE_BASIC.flags(), true);
        assert_eq!(mode, AX_MODE_BASIC);
        mode.set_mode(AX_MODE_WEB_CONTENTS_ONLY.flags(), true);
        assert_eq!(mode, AX_MODE_BASIC | AX_MODE_WEB_CONTENTS_ONLY);
        mode.set_mode(AX_MODE_WEB_CONTENTS_ONLY.flags(), false);
        assert_eq!(mode, AX_MODE_BASIC & !AX_MODE_WEB_CONTENTS_ONLY);
    }

    #[test]
    fn or_equals() {
        let mut mode = AXMode::default();
        mode |= AX_MODE_BASIC;
        assert_eq!(mode, AX_MODE_BASIC);
        assert!(!mode.has_mode(AX_MODE_WEB_CONTENTS_ONLY.flags()));
        mode |= AX_MODE_WEB_CONTENTS_ONLY;
        assert!(mode.has_mode(AX_MODE_WEB_CONTENTS_ONLY.flags()));
        mode |= AX_MODE_FORM_CONTROLS;
        assert!(mode.filter_flags() & AXMode::FORMS_AND_LABELS_ONLY != 0);
    }

    #[test]
    fn and_equals() {
        let mut mode = AXMode::default();
        mode &= AX_MODE_BASIC;
        assert_eq!(mode, AXMode::default());
        mode = AX_MODE_BASIC;
        mode &= AX_MODE_BASIC;
        assert_eq!(mode, AX_MODE_BASIC);
        mode = AXMode::from_flags(AXMode::WEB_CONTENTS | AXMode::INLINE_TEXT_BOXES);
        mode &= AXMode::from_flags(AXMode::NATIVE_APIS | AXMode::WEB_CONTENTS);
        assert_eq!(mode, AXMode::from_flags(AXMode::WEB_CONTENTS));
    }

    #[test]
    fn invert() {
        let mut mode = !AXMode::default();
        assert_eq!(mode.flags(), !0u32);
        assert_eq!(mode.filter_flags(), !0u32);
        mode = !AX_MODE_BASIC;
        assert!(!mode.has_mode(AXMode::NATIVE_APIS));
        assert!(!mode.has_mode(AXMode::WEB_CONTENTS));
        assert!(mode.has_mode(AXMode::INLINE_TEXT_BOXES));
    }

    #[test]
    fn equality() {
        assert!(AX_MODE_BASIC == AX_MODE_BASIC);
        assert!(AX_MODE_BASIC != AX_MODE_COMPLETE);
        assert!(
            AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY)
                == AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY)
        );
        assert!(
            AXMode::with_filter_flags(AXMode::NATIVE_APIS, AXMode::FORMS_AND_LABELS_ONLY)
                != AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY)
        );
    }

    #[test]
    fn inequality() {
        assert!(!(AX_MODE_BASIC != AX_MODE_BASIC));
        assert!(AX_MODE_BASIC != AX_MODE_COMPLETE);
        assert!(
            !(AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY)
                != AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY))
        );
        assert!(
            AXMode::with_filter_flags(AXMode::NATIVE_APIS, AXMode::FORMS_AND_LABELS_ONLY)
                != AXMode::with_filter_flags(AXMode::NONE, AXMode::FORMS_AND_LABELS_ONLY)
        );
    }

    #[test]
    fn or() {
        assert_eq!(
            AX_MODE_BASIC,
            AXMode::from_flags(AXMode::NATIVE_APIS) | AXMode::from_flags(AXMode::WEB_CONTENTS)
        );
        assert_eq!(AX_MODE_BASIC, AXMode::default() | AX_MODE_BASIC);
        assert_eq!(
            AX_MODE_FORM_CONTROLS,
            AXMode::default() | AX_MODE_FORM_CONTROLS
        );
    }

    #[test]
    fn and() {
        assert_eq!(
            AX_MODE_BASIC,
            AXMode::from_flags(AXMode::NATIVE_APIS | AXMode::WEB_CONTENTS)
                & AXMode::from_flags(AXMode::NATIVE_APIS | AXMode::WEB_CONTENTS)
        );
        assert_eq!(AXMode::default(), AX_MODE_BASIC & AXMode::default());
        assert_eq!(
            AX_MODE_FORM_CONTROLS,
            AXMode::with_filter_flags(u32::MAX, u32::MAX) & AX_MODE_FORM_CONTROLS
        );
    }
}
