// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/facilitated_payments/core/features/features.h` and `.cc`, for
//! the platforms other than Android. The Android-only features are not ported.

use chromium_base::feature::{Feature, FeatureParam};

/// `payments::facilitated::kDeferPixAccountLinkingTokenFetch`.
pub static DEFER_PIX_ACCOUNT_LINKING_TOKEN_FETCH: Feature = Feature {
    name: "DeferPixAccountLinkingTokenFetch",
    enabled_by_default: false,
};

/// `payments::facilitated::kDisableFacilitatedPaymentsMerchantAllowlist`.
pub static DISABLE_FACILITATED_PAYMENTS_MERCHANT_ALLOWLIST: Feature = Feature {
    name: "DisableFacilitatedPaymentsMerchantAllowlist",
    enabled_by_default: false,
};

/// `payments::facilitated::kEnableDesktopQrCodeDetection`.
pub static ENABLE_DESKTOP_QR_CODE_DETECTION: Feature = Feature {
    name: "EnableDesktopQrCodeDetection",
    enabled_by_default: false,
};

/// `payments::facilitated::kQrCodeDetectionKeywords`.
pub static QR_CODE_DETECTION_KEYWORDS: FeatureParam<&'static str> = FeatureParam {
    feature: &ENABLE_DESKTOP_QR_CODE_DETECTION,
    name: "keywords",
    default: "checkout,pagamento,pix,payment",
};

/// `payments::facilitated::kQrCodeDetectionMinImageSize`.
pub static QR_CODE_DETECTION_MIN_IMAGE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &ENABLE_DESKTOP_QR_CODE_DETECTION,
    name: "min_image_size",
    default: 50,
};

/// `payments::facilitated::kQrCodeDetectionMaxAspectRatio`.
pub static QR_CODE_DETECTION_MAX_ASPECT_RATIO: FeatureParam<f64> = FeatureParam {
    feature: &ENABLE_DESKTOP_QR_CODE_DETECTION,
    name: "max_aspect_ratio",
    default: 1.2,
};

/// `payments::facilitated::kQrCodeDetectionRequireKeywordMatch`.
pub static QR_CODE_DETECTION_REQUIRE_KEYWORD_MATCH: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_DESKTOP_QR_CODE_DETECTION,
    name: "require_keyword_match",
    default: false,
};

/// `payments::facilitated::kEnableEwalletNewAccountLinking`.
pub static ENABLE_EWALLET_NEW_ACCOUNT_LINKING: Feature = Feature {
    name: "EnableEwalletNewAccountLinking",
    enabled_by_default: false,
};

/// `payments::facilitated::kEnablePixAccountLinkingNative`.
pub static ENABLE_PIX_ACCOUNT_LINKING_NATIVE: Feature = Feature {
    name: "EnablePixAccountLinkingNative",
    enabled_by_default: true,
};

/// `payments::facilitated::kPixAccountLinkingNativeTriggerDelaySeconds`.
pub static PIX_ACCOUNT_LINKING_NATIVE_TRIGGER_DELAY_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &ENABLE_PIX_ACCOUNT_LINKING_NATIVE,
    name: "trigger_delay_seconds",
    default: 7,
};

/// `payments::facilitated::kEnablePixInCct`.
pub static ENABLE_PIX_IN_CCT: Feature = Feature {
    name: "EnablePixInCct",
    enabled_by_default: true,
};

/// `payments::facilitated::kEnablePixPayflowInGmsCore`.
pub static ENABLE_PIX_PAYFLOW_IN_GMS_CORE: Feature = Feature {
    name: "EnablePixPayflowInGmsCore",
    enabled_by_default: false,
};

/// `payments::facilitated::kEnablePixPaymentsInLandscapeMode`.
pub static ENABLE_PIX_PAYMENTS_IN_LANDSCAPE_MODE: Feature = Feature {
    name: "EnablePixPaymentsInLandscapeMode",
    enabled_by_default: false,
};
