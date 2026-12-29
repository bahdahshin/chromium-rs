// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_sync_bridge_impl_unittest.cc`: the tests of
//! the bridge, with the fixture of [`fixture`] and the fakes of its
//! collaborators.
//!
//! The Nigori keys are the real `components-sync-s3` keys with the reference
//! primitives of `crypto-s1`. The key pairs and the HPKE calls are the
//! stand-ins of [`test_lib`], as in the cryptographer tests of
//! `components-sync-s5`.

mod fixture;
mod matchers;
mod part_basic;
mod part_conflicts;
mod part_cross_user;
mod part_cross_user2;
mod part_cross_user3;
mod part_custom;
mod part_custom2;
mod part_debugging;
mod part_ignore;
mod part_ignore2;
mod part_implicit;
mod part_keypair;
mod part_keypair2;
mod part_keystore;
mod part_keystore2;
mod part_migrate;
mod part_passphrase;
mod part_time;
mod part_time2;
mod part_trusted;
mod part_trusted10;
mod part_trusted2;
mod part_trusted3;
mod part_trusted4;
mod part_trusted5;
mod part_trusted6;
mod part_trusted7;
mod part_trusted8;
mod part_trusted9;
mod test_lib;
mod utils;
