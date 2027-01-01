// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/dom_storage/features.{h,cc}`.
//!
//! The C++ `base::FeatureList` is global. Here the state is passed in as a
//! `&FeatureList`, so the functions that read it take that argument.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `storage::kDomStorageSqlite`: SQLite for local and session storage, on disk
/// and in memory.
pub const DOM_STORAGE_SQLITE: Feature = Feature {
    name: "DomStorageSqlite",
    enabled_by_default: false,
};

/// `storage::kDomStorageSqliteInMemory`: SQLite for in-memory storage only.
pub const DOM_STORAGE_SQLITE_IN_MEMORY: Feature = Feature {
    name: "DomStorageSqliteInMemory",
    enabled_by_default: true,
};

/// `storage::kDomStorageSqliteMigration`: migrates idle LevelDB databases.
pub const DOM_STORAGE_SQLITE_MIGRATION: Feature = Feature {
    name: "DomStorageSqliteMigration",
    enabled_by_default: false,
};

/// `storage::kDomStorageSqliteMigrationInactivityTimeoutParam`: how long an
/// on-disk LevelDB must be idle before it is migrated.
pub const DOM_STORAGE_SQLITE_MIGRATION_INACTIVITY_TIMEOUT_PARAM: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &DOM_STORAGE_SQLITE_MIGRATION,
        name: "DomStorageSqliteMigrationInactivityTimeoutParam",
        default: DOM_STORAGE_SQLITE_MIGRATION_INACTIVITY_TIMEOUT,
    };

/// `storage::kDomStorageSqliteMigrationVerification`: checks the database
/// after migration. This is expensive: it reads both databases in full.
pub const DOM_STORAGE_SQLITE_MIGRATION_VERIFICATION: FeatureParam<bool> = FeatureParam {
    feature: &DOM_STORAGE_SQLITE_MIGRATION,
    name: "DomStorageSqliteMigrationVerification",
    default: false,
};

/// `storage::kDomStorageSqliteMigrationInactivityTimeout`: 45 seconds.
pub const DOM_STORAGE_SQLITE_MIGRATION_INACTIVITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(45);

/// `storage::DomStorageSqliteRolloutStage`. The parameter values are the names
/// in `DOM_STORAGE_SQLITE_NEW_DATABASES_STAGES`. Adding, removing and
/// reordering values is fine, but the table must be updated with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomStorageSqliteRolloutStage {
    /// LevelDB only. On-disk stores emit metrics to "OnDisk".
    UseLevelDbOnly,
    /// LevelDB for new databases; existing SQLite databases stay on SQLite.
    /// On-disk stores emit metrics to "OnDisk".
    UseLevelDbForNewDatabases,
    /// Same as `UseLevelDbOnly`. Stores created in this stage emit metrics to
    /// "OnDiskExperimental"; older stores emit to "OnDisk".
    UseLevelDbAsControl,
    /// SQLite for new databases only. On-disk SQLite stores emit metrics to
    /// "OnDiskExperimental"; on-disk LevelDB stores emit to "OnDisk".
    UseSqliteForNewDatabases,
    /// SQLite only. All on-disk stores emit metrics to "OnDisk".
    UseSqliteOnly,
}

/// `storage::kDomStorageSqliteNewDatabases`: the on-disk rollout of SQLite for
/// new databases. The stage is set by `DOM_STORAGE_SQLITE_NEW_DATABASES_STAGE`.
pub const DOM_STORAGE_SQLITE_NEW_DATABASES: Feature = Feature {
    name: "DomStorageSqliteNewDatabases",
    enabled_by_default: false,
};

/// `kDomStorageSqliteNewDatabasesStages`: the parameter values of the stage.
pub const DOM_STORAGE_SQLITE_NEW_DATABASES_STAGES: &[(&str, DomStorageSqliteRolloutStage)] = &[
    (
        "UseLevelDbOnly",
        DomStorageSqliteRolloutStage::UseLevelDbOnly,
    ),
    (
        "UseLevelDbForNewDatabases",
        DomStorageSqliteRolloutStage::UseLevelDbForNewDatabases,
    ),
    (
        "UseLevelDbAsControl",
        DomStorageSqliteRolloutStage::UseLevelDbAsControl,
    ),
    (
        "UseSqliteForNewDatabases",
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases,
    ),
    ("UseSqliteOnly", DomStorageSqliteRolloutStage::UseSqliteOnly),
];

/// `storage::kDomStorageSqliteNewDatabasesStage`: the stage used for new
/// on-disk databases when the feature is on.
pub const DOM_STORAGE_SQLITE_NEW_DATABASES_STAGE: EnumFeatureParam<DomStorageSqliteRolloutStage> =
    EnumFeatureParam {
        feature: &DOM_STORAGE_SQLITE_NEW_DATABASES,
        name: "DomStorageSqliteNewDatabasesStage",
        default: DomStorageSqliteRolloutStage::UseLevelDbForNewDatabases,
        options: DOM_STORAGE_SQLITE_NEW_DATABASES_STAGES,
    };

/// `storage::GetSqliteRolloutStage`: the rollout stage for a DomStorage
/// database, from all the feature flags. For in-memory databases the result is
/// `UseSqliteOnly` or `UseLevelDbOnly`, as the on-disk stages do not apply.
pub fn get_sqlite_rollout_stage(
    features: &FeatureList,
    in_memory: bool,
) -> DomStorageSqliteRolloutStage {
    if features.is_enabled(&DOM_STORAGE_SQLITE) {
        return DomStorageSqliteRolloutStage::UseSqliteOnly;
    }
    if in_memory {
        return if features.is_enabled(&DOM_STORAGE_SQLITE_IN_MEMORY) {
            DomStorageSqliteRolloutStage::UseSqliteOnly
        } else {
            DomStorageSqliteRolloutStage::UseLevelDbOnly
        };
    }
    DOM_STORAGE_SQLITE_NEW_DATABASES_STAGE.get(features)
}

/// `storage::IsExperimentalRolloutStage`: the experimental stages need the
/// disk state to choose the database path and the histogram suffix.
pub fn is_experimental_rollout_stage(stage: DomStorageSqliteRolloutStage) -> bool {
    stage == DomStorageSqliteRolloutStage::UseLevelDbAsControl
        || stage == DomStorageSqliteRolloutStage::UseSqliteForNewDatabases
}

/// `storage::ShouldUseSqlite`. `leveldb_exists` is true when a non-empty
/// LevelDB directory exists on disk.
///
/// For `UseLevelDbForNewDatabases` the answer depends on whether a SQLite
/// database exists. The caller must check that first, as this function does not
/// know it, and returns `false` for this stage.
pub fn should_use_sqlite(stage: DomStorageSqliteRolloutStage, leveldb_exists: bool) -> bool {
    match stage {
        DomStorageSqliteRolloutStage::UseLevelDbOnly
        | DomStorageSqliteRolloutStage::UseLevelDbAsControl => false,
        DomStorageSqliteRolloutStage::UseSqliteForNewDatabases => !leveldb_exists,
        DomStorageSqliteRolloutStage::UseSqliteOnly => true,
        DomStorageSqliteRolloutStage::UseLevelDbForNewDatabases => false,
    }
}

/// `storage::ShouldWriteExpTag`: whether the experimental tag file is written
/// after a new LevelDB database is created.
pub fn should_write_exp_tag(stage: DomStorageSqliteRolloutStage, leveldb_exists: bool) -> bool {
    stage == DomStorageSqliteRolloutStage::UseLevelDbAsControl && !leveldb_exists
}
