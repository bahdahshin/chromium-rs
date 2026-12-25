// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::UnsafeSharedMemoryRegion`, as an owned handle.
//!
//! It holds the file descriptor, size and identity of the memory. Mapping it
//! needs `unsafe` code, so that is left to the caller.

use std::os::fd::OwnedFd;

use crate::token::Token;

/// `base::UnsafeSharedMemoryRegion`. The default has no memory.
#[derive(Debug, Default)]
pub struct UnsafeSharedMemoryRegion(Option<(OwnedFd, usize, Token)>);

impl UnsafeSharedMemoryRegion {
    /// `Deserialize`: takes the descriptor over. Nothing is checked.
    pub fn new(fd: OwnedFd, size: usize, guid: Token) -> Self {
        Self(Some((fd, size, guid)))
    }
    /// `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.0.is_some()
    }
    /// `Duplicate`: the same memory with another descriptor. Not valid if this
    /// one is not, or if the system has no descriptors left.
    pub fn duplicate(&self) -> Self {
        Self(
            self.0
                .as_ref()
                .and_then(|(fd, size, guid)| Some((fd.try_clone().ok()?, *size, *guid))),
        )
    }
    /// Moves the region out, and leaves one that is not valid.
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }
    /// `GetSize`: 0 if not valid.
    pub fn size(&self) -> usize {
        self.0.as_ref().map_or(0, |(_, size, _)| *size)
    }
    /// `GetGUID`.
    pub fn guid(&self) -> Option<&Token> {
        self.0.as_ref().map(|(_, _, guid)| guid)
    }
    /// `TakeHandleForSerialization`.
    pub fn into_parts(self) -> Option<(OwnedFd, usize, Token)> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_and_take() -> std::io::Result<()> {
        let fd = std::fs::File::open("/dev/null")?.into();
        let mut region = UnsafeSharedMemoryRegion::new(fd, 5, Token::default());
        let copy = region.duplicate();
        assert!(region.take().is_valid());
        assert!(!region.is_valid() && !region.duplicate().is_valid());
        assert_eq!((5, 0), (copy.size(), region.size()));
        Ok(())
    }
}
