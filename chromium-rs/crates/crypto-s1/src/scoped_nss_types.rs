// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Owning pointers for NSS objects. The NSS destroy functions run in the `Drop`
//! of each object type, so the destroyers in C++ are not needed.

use crate::nss_api::NssLibrary;

/// `crypto::ScopedPK11Context`.
pub type ScopedPK11Context<N> = Option<<N as NssLibrary>::Context>;
/// `crypto::ScopedPK11Slot`. The slot is freed when it is dropped.
pub type ScopedPK11Slot<N> = Option<<N as NssLibrary>::Slot>;
/// `crypto::ScopedPK11SlotList`.
pub type ScopedPK11SlotList<N> = Option<<N as NssLibrary>::SlotList>;
/// `crypto::ScopedSECKEYPublicKeyList`.
pub type ScopedSECKEYPublicKeyList<N> = Option<<N as NssLibrary>::PublicKeyList>;
/// `crypto::ScopedPK11SymKey`.
pub type ScopedPK11SymKey<N> = Option<<N as NssLibrary>::SymKey>;
/// `crypto::ScopedSECKEYPublicKey`.
pub type ScopedSECKEYPublicKey<N> = Option<<N as NssLibrary>::PublicKey>;
/// `crypto::ScopedSECKEYPrivateKey`.
pub type ScopedSECKEYPrivateKey<N> = Option<<N as NssLibrary>::PrivateKey>;
/// `crypto::ScopedSECAlgorithmID`.
pub type ScopedSECAlgorithmID<N> = Option<<N as NssLibrary>::AlgorithmId>;
/// `crypto::ScopedSECItem`.
pub type ScopedSECItem<N> = Option<<N as NssLibrary>::Item>;
/// `crypto::ScopedPLArenaPool`.
pub type ScopedPLArenaPool<N> = Option<<N as NssLibrary>::Arena>;
/// `crypto::ScopedCERTSubjectPublicKeyInfo`.
pub type ScopedCERTSubjectPublicKeyInfo<N> = Option<<N as NssLibrary>::SubjectPublicKeyInfo>;
/// `crypto::ScopedCERTCertList`.
pub type ScopedCERTCertList<N> = Option<<N as NssLibrary>::CertList>;
