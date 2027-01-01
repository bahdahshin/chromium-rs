// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/upgrade_detector/get_installed_version.{h,cc}`, and of
//! `get_installed_version_linux.cc`, which defines `GetInstalledVersion()`.
//!
//! `base::Version` is a type parameter here: [`BaseVersion`]. The C++ runs the
//! browser binary with `--product-version` (`base::GetAppOutput`). That process
//! call is the [`ProductVersionOutput`] trait.

use chromium_base::task::RemotePoster;

/// The parts of `base::Version` that this file uses.
pub trait BaseVersion: Clone + Send + 'static {
    /// `base::Version()`: a version that is not valid.
    fn invalid() -> Self;

    /// `base::Version(std::string)`: parses the bytes of a version string.
    fn from_bytes(version: &[u8]) -> Self;

    /// `base::Version::IsValid()`.
    fn is_valid(&self) -> bool;
}

/// The reply of the browser binary to `--product-version`.
pub trait ProductVersionOutput: Send + 'static {
    /// `base::GetAppOutput()` of the current command line with
    /// `--product-version`. `None` if the process could not be run or failed.
    fn get_app_output(&self) -> Option<Vec<u8>>;
}

/// `InstalledAndCriticalVersion`: the installed version, and the version below
/// which the running browser has a critical flaw.
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledAndCriticalVersion<V> {
    /// The installed version (not necessarily the one that is running). May be
    /// invalid in case of failure reading the installed version.
    pub installed_version: V,
    /// An optional critical version. A running version lower than this is
    /// presumed to have a critical flaw that must be fixed as soon as possible.
    pub critical_version: Option<V>,
}

impl<V> InstalledAndCriticalVersion<V> {
    /// `InstalledAndCriticalVersion(base::Version the_installed_version)`.
    pub fn new(installed_version: V) -> Self {
        Self {
            installed_version,
            critical_version: None,
        }
    }

    /// `InstalledAndCriticalVersion(installed, critical)`.
    pub fn new_with_critical_version(installed_version: V, critical_version: V) -> Self {
        Self {
            installed_version,
            critical_version: Some(critical_version),
        }
    }
}

/// `InstalledVersionCallback`: runs on the sequence that asked for the version.
pub type InstalledVersionCallback<V> = Box<dyn FnOnce(InstalledAndCriticalVersion<V>) + Send>;

/// `GetInstalledVersionSynchronous()`: the version from the reply of the
/// browser binary, with its surrounding whitespace removed.
fn get_installed_version_synchronous<V: BaseVersion>(
    reply: Option<&[u8]>,
) -> InstalledAndCriticalVersion<V> {
    let installed_version = match reply {
        Some(bytes) => V::from_bytes(trim_whitespace(bytes)),
        None => V::invalid(),
    };
    // A failure may come from a browser that predates `--product-version`.
    InstalledAndCriticalVersion::new(installed_version)
}

/// `TrimWhitespaceASCII(text, TRIM_ALL)`: removes the six ASCII whitespace
/// characters from both ends of `bytes`.
fn trim_whitespace(bytes: &[u8]) -> &[u8] {
    let is_space = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let start = bytes
        .iter()
        .position(|byte| !is_space(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !is_space(byte))
        .map_or(start, |last| last + 1);
    &bytes[start..end.max(start)]
}

/// `GetInstalledVersion()`: runs the version query on a background thread, and
/// runs `callback` on the task queue that `poster` posts to.
pub fn get_installed_version<V: BaseVersion, R: ProductVersionOutput>(
    reader: R,
    poster: RemotePoster,
    callback: InstalledVersionCallback<V>,
) {
    std::thread::spawn(move || {
        let reply = reader.get_app_output();
        let result = get_installed_version_synchronous::<V>(reply.as_deref());
        // The reply is dropped when the queue has shut down, as the C++ task
        // is with CONTINUE_ON_SHUTDOWN.
        let _ = poster.post(move || callback(result));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version that keeps its text, and is valid when it is not empty.
    #[derive(Clone, Debug, PartialEq)]
    struct TextVersion(Vec<u8>);

    impl BaseVersion for TextVersion {
        fn invalid() -> Self {
            TextVersion(Vec::new())
        }

        fn from_bytes(version: &[u8]) -> Self {
            TextVersion(version.to_vec())
        }

        fn is_valid(&self) -> bool {
            !self.0.is_empty()
        }
    }

    #[test]
    fn reply_is_trimmed() {
        let result = get_installed_version_synchronous::<TextVersion>(Some(b" \t1.2.3\r\n"));
        assert_eq!(result.installed_version, TextVersion(b"1.2.3".to_vec()));
        assert!(result.installed_version.is_valid());
        assert_eq!(result.critical_version, None);
    }

    #[test]
    fn failure_gives_an_invalid_version() {
        let result = get_installed_version_synchronous::<TextVersion>(None);
        assert!(!result.installed_version.is_valid());
        assert_eq!(result.critical_version, None);
    }

    #[test]
    fn vertical_tab_and_form_feed_are_trimmed() {
        assert_eq!(trim_whitespace(b"\x0b\x0c9\x0b"), b"9");
        assert_eq!(trim_whitespace(b" \x0b "), b"");
        assert_eq!(trim_whitespace(b"a b"), b"a b");
    }

    #[test]
    fn critical_version_is_kept() {
        let result = InstalledAndCriticalVersion::new_with_critical_version(
            TextVersion(b"2".to_vec()),
            TextVersion(b"1".to_vec()),
        );
        assert_eq!(result.critical_version, Some(TextVersion(b"1".to_vec())));
    }
}
