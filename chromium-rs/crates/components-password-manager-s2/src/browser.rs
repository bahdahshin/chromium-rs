// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/`: the files of this slice
//! and the directories `actor_login`, `generation`, `import`, `leak_detection`
//! and `password_change`.

pub mod actor_login;
pub mod generation;
pub mod hash_password_manager;
pub mod hsts_query;
pub mod http_auth_manager;
pub mod import;
pub mod leak_detection;
pub mod password_change;
pub mod password_hash_data;
pub mod password_manager_setting;
pub mod password_manager_settings_service;
