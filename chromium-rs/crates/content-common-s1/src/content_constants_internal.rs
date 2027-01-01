// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/content_constants_internal.h`.
//!
//! The Accept header depends on two build flags: `ENABLE_DAV1D_DECODER`
//! (AVIF) and `ENABLE_JXL_DECODER` (JPEG XL). Rust has no preprocessor, so
//! the four build cases are the two arguments of the functions below.

/// `kMaxLengthOfDataURLString`: `base::MiB(20)`, as a number of bytes.
pub const MAX_LENGTH_OF_DATA_URL_STRING: u64 = 20 * 1024 * 1024;

const ACCEPT_WITH_AVIF: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8";
const ACCEPT_WITH_AVIF_AND_JXL: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/jxl,image/avif,image/webp,image/apng,*/*;q=0.8";
const ACCEPT_WITHOUT_AVIF: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,image/apng,*/*;q=0.8";
const ACCEPT_WITHOUT_AVIF_WITH_JXL: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/jxl,image/webp,image/apng,*/*;q=0.8";

/// `kFrameAcceptHeaderValue`: the Accept header of frame requests.
///
/// `has_dav1d_decoder` is `ENABLE_DAV1D_DECODER`, and `has_jxl_decoder` is
/// `ENABLE_JXL_DECODER`.
pub fn frame_accept_header_value(has_dav1d_decoder: bool, has_jxl_decoder: bool) -> &'static str {
    match (has_dav1d_decoder, has_jxl_decoder) {
        (true, _) => ACCEPT_WITH_AVIF,
        (false, _) => ACCEPT_WITHOUT_AVIF,
    }
}

/// `kFrameAcceptHeaderValueWithJxl`. It exists only in the builds that have
/// the JXL decoder, so the result is `None` in the others.
pub fn frame_accept_header_value_with_jxl(
    has_dav1d_decoder: bool,
    has_jxl_decoder: bool,
) -> Option<&'static str> {
    if !has_jxl_decoder {
        return None;
    }
    if has_dav1d_decoder {
        Some(ACCEPT_WITH_AVIF_AND_JXL)
    } else {
        Some(ACCEPT_WITHOUT_AVIF_WITH_JXL)
    }
}

/// `kChildProcessReceiverAttachmentName`.
pub const CHILD_PROCESS_RECEIVER_ATTACHMENT_NAME: i32 = 0;
/// `kChildProcessHostRemoteAttachmentName`.
pub const CHILD_PROCESS_HOST_REMOTE_ATTACHMENT_NAME: i32 = 1;
/// `kLegacyIpcBootstrapAttachmentName`.
pub const LEGACY_IPC_BOOTSTRAP_ATTACHMENT_NAME: i32 = 2;
/// `kGPUChannelAttachmentName`.
pub const GPU_CHANNEL_ATTACHMENT_NAME: i32 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_header_follows_the_build_flags() {
        assert_eq!(frame_accept_header_value(true, true), ACCEPT_WITH_AVIF);
        assert_eq!(frame_accept_header_value(true, false), ACCEPT_WITH_AVIF);
        assert_eq!(frame_accept_header_value(false, true), ACCEPT_WITHOUT_AVIF);
        assert_eq!(frame_accept_header_value(false, false), ACCEPT_WITHOUT_AVIF);
        assert_eq!(
            frame_accept_header_value_with_jxl(true, true),
            Some(ACCEPT_WITH_AVIF_AND_JXL)
        );
        assert_eq!(
            frame_accept_header_value_with_jxl(false, true),
            Some(ACCEPT_WITHOUT_AVIF_WITH_JXL)
        );
        assert_eq!(frame_accept_header_value_with_jxl(true, false), None);
        assert_eq!(frame_accept_header_value_with_jxl(false, false), None);
    }

    #[test]
    fn attachment_names_and_limit() {
        assert_eq!(CHILD_PROCESS_RECEIVER_ATTACHMENT_NAME, 0);
        assert_eq!(CHILD_PROCESS_HOST_REMOTE_ATTACHMENT_NAME, 1);
        assert_eq!(LEGACY_IPC_BOOTSTRAP_ATTACHMENT_NAME, 2);
        assert_eq!(GPU_CHANNEL_ATTACHMENT_NAME, 3);
        assert_eq!(MAX_LENGTH_OF_DATA_URL_STRING, 20 * 1024 * 1024);
    }
}
