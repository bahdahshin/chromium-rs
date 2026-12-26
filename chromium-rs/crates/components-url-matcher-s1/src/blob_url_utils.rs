// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `storage/browser/blob/blob_url_utils.{h,cc}`.
//!
//! `GURL` does not know the format of blob URLs. It treats them as path URLs,
//! which do not have a fragment, so the fragment is handled on the spec here.

use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// Returns whether `url` contains a hash fragment.
pub fn url_has_fragment(url: &GURL) -> bool {
    url.spec().contains(&b'#')
}

/// Returns `url` with any hash fragment stripped. If `url` has no fragment,
/// this returns `url` unchanged.
pub fn clear_url_fragment<D: UrlFunctions>(deps: &D, url: &GURL) -> GURL {
    match url.spec().iter().position(|&byte| byte == b'#') {
        None => url.clone(),
        Some(hash_pos) => {
            let spec = url.spec().get(..hash_pos).unwrap_or_default();
            GURL::from_bytes(deps, spec)
        }
    }
}
