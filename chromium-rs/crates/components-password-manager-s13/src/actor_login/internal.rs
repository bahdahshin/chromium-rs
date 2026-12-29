// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `actor_login/internal` of `components/password_manager/core/browser`.

pub mod actor_login_duplicate_permission_cleaner;

pub mod actor_login_permission_cleaning_service_impl;

#[cfg(test)]
mod actor_login_duplicate_permission_cleaner_tests;
