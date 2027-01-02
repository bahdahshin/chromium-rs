// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/attachment.{h,cc}`.
//!
//! C++ `Attachment` is an abstract class. The data it holds is [`Attachment`],
//! and the pure virtual methods are [`AttachmentKind`]. The share target and the
//! share type are types of the Nearby Share mojom, which is not in this crate:
//! they are associated types of the trait.

use third_party_api::crypto::SecureRandom;

/// `Attachment::Family`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    File,
    Text,
    WifiCredentials,
}

impl Family {
    /// `kMaxValue`.
    pub const MAX_VALUE: Family = Family::WifiCredentials;
}

/// The data of `Attachment`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    id: i64,
    family: Family,
    size: i64,
}

/// `CreateRandomId()`: eight random bytes, read as an `int64_t`.
fn create_random_id(random: &dyn SecureRandom) -> i64 {
    let mut bytes = [0u8; 8];
    random.fill(&mut bytes);
    i64::from_ne_bytes(bytes)
}

impl Attachment {
    /// `Attachment(Family, int64_t)`: the id is random.
    pub fn new(family: Family, size: i64, random: &dyn SecureRandom) -> Self {
        Self {
            id: create_random_id(random),
            family,
            size,
        }
    }

    /// `Attachment(int64_t, Family, int64_t)`.
    pub fn with_id(id: i64, family: Family, size: i64) -> Self {
        Self { id, family, size }
    }

    /// `id()`.
    pub fn id(&self) -> i64 {
        self.id
    }

    /// `family()`.
    pub fn family(&self) -> Family {
        self.family
    }

    /// `size()`.
    pub fn size(&self) -> i64 {
        self.size
    }

    /// `set_size()`.
    pub fn set_size(&mut self, size: i64) {
        self.size = size;
    }
}

/// The pure virtual methods of `Attachment`. An attachment holds an
/// [`Attachment`] and gives it out through [`AttachmentKind::base`].
pub trait AttachmentKind {
    /// The `ShareTarget` of the mojom.
    type ShareTarget;
    /// The `nearby_share::mojom::ShareType`.
    type ShareType;

    /// The data of the attachment.
    fn base(&self) -> &Attachment;

    /// `MoveToShareTarget(ShareTarget&)`.
    fn move_to_share_target(&self, share_target: &mut Self::ShareTarget);

    /// `GetDescription()`.
    fn get_description(&self) -> &str;

    /// `GetShareType()`.
    fn get_share_type(&self) -> Self::ShareType;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fills the id bytes with a known pattern.
    struct Pattern;

    impl SecureRandom for Pattern {
        fn fill(&self, out: &mut [u8]) {
            for (index, byte) in out.iter_mut().enumerate() {
                *byte = u8::try_from(index + 1).unwrap_or_default();
            }
        }
    }

    #[test]
    fn explicit_id_is_kept() {
        let attachment = Attachment::with_id(42, Family::Text, 7);
        assert_eq!(attachment.id(), 42);
        assert_eq!(attachment.family(), Family::Text);
        assert_eq!(attachment.size(), 7);
    }

    #[test]
    fn random_id_reads_the_random_bytes() {
        let attachment = Attachment::new(Family::File, 9, &Pattern);
        assert_eq!(
            attachment.id(),
            i64::from_ne_bytes([1, 2, 3, 4, 5, 6, 7, 8])
        );
        assert_eq!(attachment.family(), Family::File);
        assert_eq!(attachment.size(), 9);
    }

    #[test]
    fn set_size_changes_only_the_size() {
        let mut attachment = Attachment::with_id(1, Family::WifiCredentials, 2);
        attachment.set_size(30);
        assert_eq!(attachment.size(), 30);
        assert_eq!(attachment.id(), 1);
        assert_eq!(attachment.family(), Family::WifiCredentials);
    }

    #[test]
    fn family_max_value_is_the_last_family() {
        assert_eq!(Family::MAX_VALUE, Family::WifiCredentials);
    }
}
