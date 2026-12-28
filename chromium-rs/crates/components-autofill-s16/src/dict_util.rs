// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `base::DictValue` and `base::Value` lookups that the payments requests
//! use: `FindStr`, `FindBool`, `FindDict` and `FindList`. Each returns `None`
//! when the key is missing or its value has another type.

use chromium_base::value::{Dict, List};

/// `DictValue::FindStr`.
pub(crate) fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(|value| value.as_str())
}

/// `DictValue::FindBool`.
pub(crate) fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(|value| value.as_bool())
}

/// `DictValue::FindDict`.
pub(crate) fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(|value| value.as_dict())
}

/// `DictValue::FindList`.
pub(crate) fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key).and_then(|value| value.as_list())
}
