// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_system_features.h` and `.cc`.

use chromium_base::feature::Feature;

/// `storage::features::kIncognitoFileSystemContextForTesting`.
pub const K_INCOGNITO_FILE_SYSTEM_CONTEXT_FOR_TESTING: Feature = Feature {
    name: "IncognitoFileSystemContextForTesting",
    enabled_by_default: false,
};

/// `storage::features::kInMemoryFileRegistryIgnoreMemoryCoordinator`.
pub const K_IN_MEMORY_FILE_REGISTRY_IGNORE_MEMORY_COORDINATOR: Feature = Feature {
    name: "InMemoryFileRegistryIgnoreMemoryCoordinator",
    enabled_by_default: true,
};

/// `storage::features::kFileSystemAccessLocalRootSymlinkCheck`.
pub const K_FILE_SYSTEM_ACCESS_LOCAL_ROOT_SYMLINK_CHECK: Feature = Feature {
    name: "FileSystemAccessLocalRootSymlinkCheck",
    enabled_by_default: true,
};
