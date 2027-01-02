// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/safe_browsing/binary_feature_extractor.h` and `.cc`,
//! with the definitions of `binary_feature_extractor_posix.cc`.
//!
//! The header declares two virtual methods that the platform files define:
//! `CheckSignature` and `ExtractImageFeaturesFromData`. Their posix definitions
//! are the default methods of [`ImageFeatureSource`], since the PE and Mach-O
//! parsers are in other files. A test replaces the source with its own
//! implementation, as the C++ mock overrides `ExtractImageFeaturesFromData`.
//!
//! The C++ `base::File` calls are `std::fs` calls. The temporary file is made
//! with mode 0600, and it is unlinked at once, as on POSIX, so that the open
//! file is its only reference. `base::GetTempDir` is the `temp_dir` argument:
//! `None` makes it fail.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientDownloadRequest_Digests, ClientDownloadRequest_ImageHeaders,
    ClientDownloadRequest_SignatureInfo,
};
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;

/// `BinaryFeatureExtractor::ExtractHeadersOption`: a bitfield that controls
/// aspects of image header extraction.
pub type ExtractHeadersOption = u32;

/// The methods of `BinaryFeatureExtractor` that the platform files define. The
/// defaults are the posix definitions.
pub trait ImageFeatureSource {
    /// `CheckSignature()`. The posix definition does nothing.
    fn check_signature(
        &self,
        _file_path: &Path,
        _signature_info: &mut ClientDownloadRequest_SignatureInfo,
    ) {
    }

    /// `ExtractImageFeaturesFromData()`. Outside macOS, the posix definition
    /// returns false and fills in nothing.
    fn extract_image_features_from_data(
        &self,
        _data: &[u8],
        _options: ExtractHeadersOption,
        _image_headers: &mut ClientDownloadRequest_ImageHeaders,
        _signed_data: Option<&mut Vec<Vec<u8>>>,
    ) -> bool {
        false
    }
}

/// The source of the posix build, which has the default methods.
pub struct PosixImageFeatureSource;

impl ImageFeatureSource for PosixImageFeatureSource {}

/// `BinaryFeatureExtractor`.
pub struct BinaryFeatureExtractor {
    source: Box<dyn ImageFeatureSource>,
    /// The hash of `ExtractDigest()`, which the C++ gets from `crypto::hash`.
    primitives: Rc<dyn Primitives>,
    /// What `base::GetTempDir()` returns, or `None` if it fails.
    temp_dir: Option<PathBuf>,
}

impl BinaryFeatureExtractor {
    /// `kDefaultOptions`.
    pub const DEFAULT_OPTIONS: ExtractHeadersOption = 0;
    /// `kOmitExports`.
    pub const OMIT_EXPORTS: ExtractHeadersOption = 1 << 0;

    /// `BinaryFeatureExtractor()` with the posix source, and the temporary
    /// directory of the process, as `base::GetTempDir()` gives.
    pub fn new(primitives: Rc<dyn Primitives>) -> Self {
        Self::with_source(
            Box::new(PosixImageFeatureSource),
            primitives,
            Some(std::env::temp_dir()),
        )
    }

    /// `BinaryFeatureExtractor()` with another source, and the temporary
    /// directory that `base::GetTempDir()` gives, or `None` if it fails.
    pub fn with_source(
        source: Box<dyn ImageFeatureSource>,
        primitives: Rc<dyn Primitives>,
        temp_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            source,
            primitives,
            temp_dir,
        }
    }

    /// `CheckSignature()`: fills in the signature information of `file_path`.
    pub fn check_signature(
        &self,
        file_path: &Path,
        signature_info: &mut ClientDownloadRequest_SignatureInfo,
    ) {
        self.source.check_signature(file_path, signature_info);
    }

    /// `ExtractImageFeatures()`: copies `file_path` to a temporary file, and
    /// extracts the features of the copy. Returns false if the copy or the
    /// mapping fails, and otherwise what `ExtractImageFeaturesFromData()`
    /// returns.
    pub fn extract_image_features(
        &self,
        file_path: &Path,
        options: ExtractHeadersOption,
        image_headers: &mut ClientDownloadRequest_ImageHeaders,
        signed_data: Option<&mut Vec<Vec<u8>>>,
    ) -> bool {
        let Some(temp_dir) = &self.temp_dir else {
            return false;
        };
        let Some((temp_path, mut temp_file)) = create_and_open_temporary_file_in_dir(temp_dir)
        else {
            return false;
        };
        // On POSIX the file is deleted at once, and the open descriptor keeps
        // it until it is closed. The result is not checked, as in the C++.
        let _ = fs::remove_file(&temp_path);
        {
            // The source is opened for reading only, and must exist.
            let Ok(mut source_file) = File::open(file_path) else {
                return false;
            };
            if std::io::copy(&mut source_file, &mut temp_file).is_err() {
                let _ = fs::remove_file(&temp_path);
                return false;
            }
        }
        let Some(bytes) = map_whole_file(&mut temp_file) else {
            return false;
        };
        self.source
            .extract_image_features_from_data(&bytes, options, image_headers, signed_data)
    }

    /// `ExtractImageFeaturesFromFile()`: as above, for a file that is already
    /// open. The extractor takes the file and closes it when done.
    pub fn extract_image_features_from_file(
        &self,
        mut file: File,
        options: ExtractHeadersOption,
        image_headers: &mut ClientDownloadRequest_ImageHeaders,
        signed_data: Option<&mut Vec<Vec<u8>>>,
    ) -> bool {
        let Some(bytes) = map_whole_file(&mut file) else {
            return false;
        };
        self.source
            .extract_image_features_from_data(&bytes, options, image_headers, signed_data)
    }

    /// `ExtractImageFeaturesFromData()`: the features of `data`, which the
    /// extractor does not keep.
    pub fn extract_image_features_from_data(
        &self,
        data: &[u8],
        options: ExtractHeadersOption,
        image_headers: &mut ClientDownloadRequest_ImageHeaders,
        signed_data: Option<&mut Vec<Vec<u8>>>,
    ) -> bool {
        self.source
            .extract_image_features_from_data(data, options, image_headers, signed_data)
    }

    /// `ExtractDigest()`: sets the SHA-256 digest of `file_path`, if the file
    /// opens and is read to its end without an error.
    pub fn extract_digest(&self, file_path: &Path, digests: &mut ClientDownloadRequest_Digests) {
        // The file is opened for reading only, and must exist.
        let Ok(mut file) = File::open(file_path) else {
            return;
        };
        let mut buf = vec![0_u8; 1 << 12];
        let mut hasher = Hasher::new(&*self.primitives, HashKind::Sha256);
        let mut reached_end = false;
        loop {
            match file.read(&mut buf) {
                Ok(0) => {
                    reached_end = true;
                    break;
                }
                Ok(read) => hasher.update(&buf[..read]),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        // The loop was left because of the end of the file, not an error.
        if reached_end {
            let mut hash = [0_u8; crypto_s1::hash::SHA256_SIZE];
            hasher.finish(&mut hash);
            digests.sha256 = Some(hash.to_vec());
        }
    }
}

/// `base::CreateAndOpenTemporaryFileInDir()` on POSIX: a new file with a name
/// that is not in use, opened for reading and writing, with mode 0600 as
/// `mkstemp` gives it. Returns its path and the open file.
fn create_and_open_temporary_file_in_dir(dir: &Path) -> Option<(PathBuf, File)> {
    static NEXT_NAME: AtomicU64 = AtomicU64::new(0);
    // A name that is in use is skipped, so a few tries are enough.
    for _ in 0..100 {
        let name = NEXT_NAME.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(
            "binary_feature_extractor_{}_{name}",
            std::process::id()
        ));
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Some((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// `MemoryMappedFile::Initialize(file)` and `bytes()`: the whole file, from
/// its start. A file of length 0 cannot be mapped, so it gives `None`, as the
/// C++ mapping fails for a length of 0.
fn map_whole_file(file: &mut File) -> Option<Vec<u8>> {
    let length = file.metadata().ok()?.len();
    if length == 0 {
        return None;
    }
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests;
