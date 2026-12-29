// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/leak_detection` of the C++ code.

pub mod bulk_leak_check_service_interface;
pub mod leak_detection_check_factory_impl;

#[cfg(test)]
mod leak_detection_check_factory_impl_tests;
