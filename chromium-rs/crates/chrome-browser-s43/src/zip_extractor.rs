// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the file check of `chrome/browser/extensions/api/image_writer_private/zip_extractor.{h,cc}`.
//!
//! Only [`is_zip_file`] is ported. `ZipExtractor::Extract` needs
//! `zip::ZipReader`, the asynchronous extraction to a file, and
//! `ExtractionProperties` from `image_writer_utils.h`. None of them is in the
//! crates, so they are not ported.

use std::io::Read;
use std::path::Path;

/// The first four bytes of a ZIP local file header: "PK\x03\x04".
/// See <https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT>.
const EXPECTED_MAGIC: [u8; 4] = [b'P', b'K', 0x03, 0x04];

/// `ZipExtractor::IsZipFile`. True when the file opens and starts with the
/// ZIP magic. A file that cannot be opened or is shorter than the magic is
/// not a ZIP file.
pub fn is_zip_file(image_path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(image_path) else {
        return false;
    };
    let mut magic = [0u8; EXPECTED_MAGIC.len()];
    file.read_exact(&mut magic).is_ok() && magic == EXPECTED_MAGIC
}
