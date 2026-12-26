// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `components/password_manager/core/browser` in this
//! crate.

pub mod actor_login;
pub mod export;
pub mod generation;
pub mod http_auth_observer;
pub mod leak_detection;
pub mod ode;
pub mod password_form;
pub mod password_form_digest;
pub mod password_store;
pub mod sharing;
pub mod stub_credentials_filter;
