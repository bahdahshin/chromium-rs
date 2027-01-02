// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/plugins/plugin_metadata.{h,cc}`.
//!
//! The C++ header stops the build unless `ENABLE_PLUGINS` is set. The Linux
//! port assumes it is set.

/// Security status of a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityStatus {
    /// The plugin must be authorized before it runs.
    RequiresAuthorization,
    /// The plugin is fully trusted.
    FullyTrusted,
}

/// Metadata of one plugin. The identifier is bytes, as the C++ `std::string`
/// holds any bytes, and the name is UTF-16 code units, as `std::u16string`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMetadata {
    identifier: Vec<u8>,
    name: Vec<u16>,
    security_status: SecurityStatus,
}

impl PluginMetadata {
    /// Creates the metadata of one plugin.
    pub fn new(identifier: Vec<u8>, name: Vec<u16>, security_status: SecurityStatus) -> Self {
        Self {
            identifier,
            name,
            security_status,
        }
    }

    /// Unique identifier for the plugin.
    pub fn identifier(&self) -> &[u8] {
        &self.identifier
    }

    /// Human-readable name of the plugin.
    pub fn name(&self) -> &[u16] {
        &self.name
    }

    /// Returns the security status of the plugin.
    pub fn security_status(&self) -> SecurityStatus {
        self.security_status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_identifier_name_and_status() {
        let name: Vec<u16> = "Plugin".encode_utf16().collect();
        let metadata = PluginMetadata::new(
            b"id\xff".to_vec(),
            name.clone(),
            SecurityStatus::RequiresAuthorization,
        );
        assert_eq!(metadata.identifier(), b"id\xff");
        assert_eq!(metadata.name(), name.as_slice());
        assert_eq!(
            metadata.security_status(),
            SecurityStatus::RequiresAuthorization
        );
    }

    #[test]
    fn fully_trusted_status_is_returned() {
        let metadata = PluginMetadata::new(Vec::new(), Vec::new(), SecurityStatus::FullyTrusted);
        assert_eq!(metadata.security_status(), SecurityStatus::FullyTrusted);
        assert!(metadata.identifier().is_empty());
        assert!(metadata.name().is_empty());
    }
}
