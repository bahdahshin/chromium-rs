// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/pickle_url_types.h`: how a `url::Origin` is written to and
//! read from a pickle.
//!
//! The C++ code specializes `net::PickleTraits<url::Origin>`. That trait is in
//! another crate, and so is `Origin`, so the specialization is the three
//! functions below. `deserialize_origin` takes the IDNA service that
//! `UnsafelyCreateTupleOriginWithoutNormalization` checks the host with.
//!
//! The format is the one of C++: a `bool` for "opaque". A tuple origin follows
//! with its scheme bytes, its host bytes and its port.

use chromium_base::pickle::{Pickle, PickleIterator};
use net_base_s7::pickle::{read_value_from_pickle, write_to_pickle};
use sandbox_linux_s3::pickle_traits::estimate_pickle_size;
use third_party_api::icu::Idna;
use url_s3::origin::Origin;

/// `PickleTraits<url::Origin>::Serialize`.
pub fn serialize_origin(pickle: &mut Pickle, origin: &Origin) {
    let is_opaque = origin.opaque();
    write_to_pickle(pickle, &is_opaque);
    if !is_opaque {
        write_to_pickle(pickle, &origin.scheme().to_vec());
        write_to_pickle(pickle, &origin.host().to_vec());
        write_to_pickle(pickle, &origin.port());
    }
}

/// `PickleTraits<url::Origin>::Deserialize`. Returns `None` if the input is not
/// a valid origin.
pub fn deserialize_origin(iter: &mut PickleIterator, idna: &dyn Idna) -> Option<Origin> {
    let is_opaque: bool = read_value_from_pickle(iter)?;
    if is_opaque {
        return Some(Origin::new());
    }
    let scheme: Vec<u8> = read_value_from_pickle(iter)?;
    let host: Vec<u8> = read_value_from_pickle(iter)?;
    let port: u16 = read_value_from_pickle(iter)?;
    // The parts are checked by the constructor, which gives `None` if they are not valid.
    Origin::unsafely_create_tuple_origin_without_normalization(idna, &scheme, &host, port)
}

/// `PickleTraits<url::Origin>::PickleSize`: the estimated size of the output for `origin`.
pub fn origin_pickle_size(origin: &Origin) -> usize {
    let is_opaque = origin.opaque();
    if is_opaque {
        estimate_pickle_size(&is_opaque)
    } else {
        estimate_pickle_size(&is_opaque)
            + estimate_pickle_size(&origin.scheme().to_vec())
            + estimate_pickle_size(&origin.host().to_vec())
            + estimate_pickle_size(&origin.port())
    }
}
