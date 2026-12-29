// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/session_cookie_delete_predicate.h`.

use std::rc::Rc;

use net_cookies_s2::cookie_constants::CookieSourceScheme;

/// `network::DeleteCookiePredicate`: a `base::RepeatingCallback`, which can be
/// copied and run many times. It is shared with `Rc`.
pub type DeleteCookiePredicate = Rc<dyn Fn(&str, CookieSourceScheme) -> bool>;
