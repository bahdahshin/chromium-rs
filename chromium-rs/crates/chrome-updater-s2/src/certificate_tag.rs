// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/certificate_tag.h` and `certificate_tag.cc`.
//!
//! `certificate_tag` manipulates "tags" in Authenticode-signed Windows
//! binaries. A tag is a superfluous certificate, a mock certificate inserted
//! into the PKCS#7 certificate chain. Its extension holds the data. Since the
//! chain is not hashed when the signature is verified, the data can change
//! without invalidating the signature.
//!
//! The library supports PE32 exe files and MSI files. The implementation is in
//! [`crate::certificate_tag_internal`].

use crate::certificate_tag_internal::{MSIBinary, PEBinary};

/// `BinaryInterface`: a binary that can carry a tag.
pub trait BinaryInterface {
    /// Returns the complete embedded tag, if any, including the tag header. It
    /// may or may not include trailing tag padding, depending on the format.
    fn tag(&self) -> Option<Vec<u8>>;

    /// Returns an updated version of the binary with `tag`, or `None` on error.
    /// If the binary already contains a tag, it is replaced.
    ///
    /// `tag` is injected directly into the binary, with no further processing.
    /// It must already be a valid Omaha 4 tag, including signature and length,
    /// to be useful.
    ///
    /// When writing over an existing tag, `tag` is presumed to be no longer
    /// than the existing tag patch space. The length is not checked against
    /// that space. When writing a new tag, `tag` is inserted as the entire tag
    /// and patch space, so a tag meant to be patched by the download server
    /// must be padded with zero bytes by the caller.
    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>>;
}

/// `CreatePEBinary`: parses a signed PE32 binary. Returns `None` if it is not
/// one, or if it has no valid certificate table.
pub fn create_pe_binary(contents: &[u8]) -> Option<Box<dyn BinaryInterface>> {
    PEBinary::parse(contents).map(|binary| Box::new(binary) as Box<dyn BinaryInterface>)
}

/// `CreateMSIBinary`: parses a signed MSI file. Returns `None` if it is not
/// one, or if it has no valid signedData stream.
pub fn create_msi_binary(contents: &[u8]) -> Option<Box<dyn BinaryInterface>> {
    MSIBinary::parse(contents).map(|binary| Box::new(binary) as Box<dyn BinaryInterface>)
}
