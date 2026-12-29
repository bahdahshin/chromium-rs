// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/shared_dictionary/shared_dictionary_getter.h`.

use std::rc::Rc;

use url_s2::gurl::GURL;

use crate::shared_dictionary::SharedDictionary;
use crate::shared_dictionary_isolation_key::SharedDictionaryIsolationKey;

/// `SharedDictionaryGetter`: a `base::RepeatingCallback` that returns the
/// dictionary for an isolation key and a request URL, or `None` for a null
/// `scoped_refptr`.
pub type SharedDictionaryGetter =
    Rc<dyn Fn(&Option<SharedDictionaryIsolationKey>, &GURL) -> Option<Rc<dyn SharedDictionary>>>;
