// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/certificate_tag_internal.h` and of the code of
//! `chrome/updater/certificate_tag.cc` that the header declares.
//!
//! The classes [`PeBinary`] and [`MsiBinary`] embed a "tag" in the superfluous
//! certificate of a signed Windows binary. They use BoringSSL's `CBS` (parse
//! cursor) and `CBB` (DER builder). Those are taken as the traits [`Cbs`] and
//! [`Cbb`], grouped in [`Bssl`]. The caller supplies an implementation. The
//! trait methods follow the BoringSSL calls one to one.
//!
//! The base class [`BinaryInterface`] is declared in
//! `chrome/updater/certificate_tag.h`. It is ported here, because the two
//! classes derive from it.
//!
//! The on-disk structures are `#[repr(C, packed)]`, as the `#pragma pack(1)`
//! of the header makes them. They are read and written field by field, so the
//! code does not depend on alignment. Multi-byte values are little endian, as
//! they are on the x86 and ARM targets of Chromium.

use std::marker::PhantomData;

/// `kTagOID`: the DER form of the extension OID 1.3.6.1.4.1.11129.2.1.9999.
pub const TAG_OID: [u8; 11] = [
    0x2b, 0x06, 0x01, 0x04, 0x01, 0xd6, 0x79, 0x02, 0x01, 0xce, 0x0f,
];

/// `kAttributeCertificateRevision`. The MSDN documentation says 0x100, but in
/// practice it is 0x200.
pub const ATTRIBUTE_CERTIFICATE_REVISION: u16 = 0x200;

/// `kAttributeCertificateTypePKCS7SignedData`.
pub const ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA: u16 = 2;

/// `kNumHeaderContentBytes`: the bytes of the MSI header that are read into
/// [`MsiHeader`].
pub const NUM_HEADER_CONTENT_BYTES: usize = 76;

/// `kNumHeaderTotalBytes`: the size of the MSI header.
pub const NUM_HEADER_TOTAL_BYTES: u32 = 512;

/// `kNumDifatHeaderEntries`: the DIFAT entries in the MSI header.
pub const NUM_DIFAT_HEADER_ENTRIES: usize = 109;

/// `kNumDirEntryBytes`: the size of a directory entry.
pub const NUM_DIR_ENTRY_BYTES: usize = 128;

/// `kMiniStreamSectorSize`.
pub const MINI_STREAM_SECTOR_SIZE: usize = 64;

/// `kMiniStreamCutoffSize`.
pub const MINI_STREAM_CUTOFF_SIZE: usize = 4096;

/// `kFatFreeSector`: an unallocated sector in the FAT or DIFAT.
pub const FAT_FREE_SECTOR: u32 = 0xFFFF_FFFF;

/// `kFatEndOfChain`: the end of a chain in the FAT, or of a DIFAT sector chain.
pub const FAT_END_OF_CHAIN: u32 = 0xFFFF_FFFE;

/// `kFatFatSector`: a FAT sector entry in the FAT.
pub const FAT_FAT_SECTOR: u32 = 0xFFFF_FFFD;

/// `kFatDifSector`: a DIFAT sector entry in the FAT.
pub const FAT_DIF_SECTOR: u32 = 0xFFFF_FFFC;

/// `kFatReserved`.
pub const FAT_RESERVED: u32 = 0xFFFF_FFFB;

/// `kMsiHeaderSignature`: the magic bytes at the start of a compound file.
pub const MSI_HEADER_SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

/// `kMsiHeaderClsid`: the class id in the header, which is all zero.
pub const MSI_HEADER_CLSID: [u8; 16] = [0; 16];

/// `kSignatureName`: UTF-16 little endian for "\u{5}DigitalSignature", with a
/// terminating zero code unit.
pub const SIGNATURE_NAME: [u8; 36] = [
    0x05, 0x00, 0x44, 0x00, 0x69, 0x00, 0x67, 0x00, 0x69, 0x00, 0x74, 0x00, 0x61, 0x00, 0x6c, 0x00,
    0x53, 0x00, 0x69, 0x00, 0x67, 0x00, 0x6e, 0x00, 0x61, 0x00, 0x74, 0x00, 0x75, 0x00, 0x72, 0x00,
    0x65, 0x00, 0x00, 0x00,
];

// ASN.1 tags used by the code below, as BoringSSL's `CBS_ASN1_*` values.
const ASN1_BOOLEAN: u8 = 0x01;
const ASN1_INTEGER: u8 = 0x02;
const ASN1_BITSTRING: u8 = 0x03;
const ASN1_OCTETSTRING: u8 = 0x04;
const ASN1_NULL: u8 = 0x05;
const ASN1_OBJECT: u8 = 0x06;
const ASN1_UTF8STRING: u8 = 0x0c;
const ASN1_SEQUENCE: u8 = 0x30;
const ASN1_SET: u8 = 0x31;
const ASN1_UTCTIME: u8 = 0x17;
/// `0 | CBS_ASN1_CONSTRUCTED | CBS_ASN1_CONTEXT_SPECIFIC`.
const ASN1_CONTEXT_0: u8 = 0xa0;
/// `1 | CBS_ASN1_CONTEXT_SPECIFIC`.
const ASN1_CONTEXT_1: u8 = 0x81;
/// `2 | CBS_ASN1_CONTEXT_SPECIFIC`.
const ASN1_CONTEXT_2: u8 = 0x82;
/// `3 | CBS_ASN1_CONSTRUCTED | CBS_ASN1_CONTEXT_SPECIFIC`.
const ASN1_CONTEXT_3: u8 = 0xa3;

// ---------------------------------------------------------------------------
// BoringSSL, taken as traits.
// ---------------------------------------------------------------------------

/// A parse cursor over borrowed bytes: the methods of BoringSSL's `CBS`.
///
/// A failed call returns `None` or `false`. The cursor is left as it was
/// after a failed call, except where the BoringSSL call advances it first.
/// The code in this module never relies on that difference.
pub trait Cbs<'a>: Clone + Sized {
    /// `CBS_init` over `data`, as `CBSFromSpan` does.
    fn from_span(data: &'a [u8]) -> Self;
    /// The bytes that are left in the cursor, as `SpanFromCBS` does.
    fn span(&self) -> &'a [u8];
    /// `CBS_len`: the number of bytes left.
    fn remaining(&self) -> usize;
    /// `CBS_skip`.
    fn skip(&mut self, n: usize) -> bool;
    /// `CBS_get_u16le`.
    fn get_u16le(&mut self) -> Option<u16>;
    /// `CBS_get_u32le`.
    fn get_u32le(&mut self) -> Option<u32>;
    /// `CBS_get_bytes`: the next `n` bytes as a cursor.
    fn get_bytes(&mut self, n: usize) -> Option<Self>;
    /// `CBS_get_asn1` with a fixed tag: the contents of the next element.
    fn get_asn1(&mut self, tag: u8) -> Option<Self>;
    /// `CBS_get_asn1_element` with a fixed tag: the whole next element,
    /// including its header.
    fn get_asn1_element(&mut self, tag: u8) -> Option<Self>;
    /// `CBS_get_any_asn1_element`: the whole next element, of any tag.
    fn get_any_asn1_element(&mut self) -> Option<Self>;
    /// `CBS_get_optional_asn1`. The outer `None` is a parse error. The inner
    /// value is the contents of the element, or `None` when the tag is absent.
    fn get_optional_asn1(&mut self, tag: u8) -> Option<Option<Self>>;
    /// `CBS_peek_asn1_tag`.
    fn peek_asn1_tag(&self, tag: u8) -> bool;
}

/// A DER builder: the methods of BoringSSL's `CBB`.
///
/// A child element is written by a closure. [`Cbb::add_asn1`] gives the
/// closure the same builder, and everything the closure writes becomes the
/// contents of the child. This is how `CBB_add_asn1` and `CBB_flush` nest.
pub trait Cbb: Sized {
    /// `CBB_init`: an empty builder.
    fn new_builder() -> Self;
    /// `CBB_add_bytes`.
    fn add_bytes(&mut self, bytes: &[u8]) -> bool;
    /// `CBB_add_asn1` with `CBB_flush`: writes one element with `tag` whose
    /// contents are written by `f`.
    fn add_asn1<F: FnOnce(&mut Self) -> bool>(&mut self, tag: u8, f: F) -> bool;
    /// `CBB_add_asn1_uint64`: a non-negative DER INTEGER.
    fn add_asn1_uint64(&mut self, value: u64) -> bool {
        let bytes = der_uint_contents(value);
        self.add_asn1(ASN1_INTEGER, |c| c.add_bytes(&bytes))
    }
    /// The bytes that were written, as `CBB_finish` returns them.
    fn into_bytes(self) -> Vec<u8>;
}

/// The contents of a DER INTEGER for a non-negative value.
fn der_uint_contents(value: u64) -> Vec<u8> {
    let be = value.to_be_bytes();
    let first = be.iter().position(|&b| b != 0).unwrap_or(be.len() - 1);
    let mut out = Vec::with_capacity(9);
    if be.get(first).is_some_and(|&b| b & 0x80 != 0) {
        out.push(0);
    }
    out.extend_from_slice(be.get(first..).unwrap_or(&[]));
    out
}

/// The BoringSSL library: one parse cursor type and one builder type.
pub trait Bssl {
    /// The parse cursor, `CBS`.
    type Cbs<'a>: Cbs<'a>;
    /// The DER builder, `CBB`.
    type Cbb: Cbb;
}

/// `CBSFromSpan`.
fn cbs_from_span<'a, B: Bssl>(span: &'a [u8]) -> B::Cbs<'a> {
    <B::Cbs<'a> as Cbs<'a>>::from_span(span)
}

/// `SpanFromCBS`.
pub fn span_from_cbs<'a, C: Cbs<'a>>(cbs: &C) -> &'a [u8] {
    cbs.span()
}

// ---------------------------------------------------------------------------
// Base class and the signed binaries.
// ---------------------------------------------------------------------------

/// `BinaryInterface`: a signed binary that can carry a tag. Declared in
/// `chrome/updater/certificate_tag.h`.
pub trait BinaryInterface {
    /// Returns the complete embedded tag, if any, including the tag header.
    fn tag(&self) -> Option<Vec<u8>>;
    /// Returns an updated image of the binary with `tag`, or `None` on error.
    /// If the binary already has a tag, it is replaced.
    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>>;
}

/// The outcome of `ParseTagImpl`.
#[derive(Debug, PartialEq, Eq)]
enum ParsedTag<'a> {
    /// A parse error occurred.
    Failed,
    /// No parse error occurred, but there is no tag extension.
    Empty,
    /// The tag extension was found, with its contents.
    Tag(&'a [u8]),
}

/// `ParseTagImpl`: finds the tag extension of the last certificate in the
/// `signed_data` PKCS#7 object.
fn parse_tag_impl<'a, B: Bssl>(signed_data: &'a [u8]) -> ParsedTag<'a> {
    // See https://tools.ietf.org/html/rfc2315#section-7
    let Some(mut content_info) = cbs_from_span::<B>(signed_data).get_asn1(ASN1_SEQUENCE) else {
        return ParsedTag::Failed;
    };
    if content_info.get_asn1(ASN1_OBJECT).is_none() {
        return ParsedTag::Failed;
    }
    let Some(mut pkcs7_outer) = content_info.get_asn1(ASN1_CONTEXT_0) else {
        return ParsedTag::Failed;
    };
    // See https://tools.ietf.org/html/rfc2315#section-9.1
    let Some(mut pkcs7) = pkcs7_outer.get_asn1(ASN1_SEQUENCE) else {
        return ParsedTag::Failed;
    };
    // version, digests, contentInfo
    if pkcs7.get_asn1(ASN1_INTEGER).is_none()
        || pkcs7.get_asn1(ASN1_SET).is_none()
        || pkcs7.get_asn1(ASN1_SEQUENCE).is_none()
    {
        return ParsedTag::Failed;
    }
    let Some(mut certs) = pkcs7.get_asn1(ASN1_CONTEXT_0) else {
        return ParsedTag::Failed;
    };
    let mut last_cert = None;
    while certs.remaining() > 0 {
        let Some(cert) = certs.get_asn1(ASN1_SEQUENCE) else {
            return ParsedTag::Failed;
        };
        last_cert = Some(cert);
    }
    let Some(mut last_cert) = last_cert else {
        return ParsedTag::Failed;
    };

    // See https://tools.ietf.org/html/rfc5280#section-4.1
    let Some(mut tbs_cert) = last_cert.get_asn1(ASN1_SEQUENCE) else {
        return ParsedTag::Failed;
    };
    // version (optional), serialNumber, signature, issuer, validity, subject,
    // subjectPublicKeyInfo, issuerUniqueID (optional), subjectUniqueID
    // (optional), extensions (optional).
    if tbs_cert.get_optional_asn1(ASN1_CONTEXT_0).is_none()
        || tbs_cert.get_asn1(ASN1_INTEGER).is_none()
        || tbs_cert.get_asn1(ASN1_SEQUENCE).is_none()
        || tbs_cert.get_asn1(ASN1_SEQUENCE).is_none()
        || tbs_cert.get_asn1(ASN1_SEQUENCE).is_none()
        || tbs_cert.get_asn1(ASN1_SEQUENCE).is_none()
        || tbs_cert.get_asn1(ASN1_SEQUENCE).is_none()
        || tbs_cert.get_optional_asn1(ASN1_CONTEXT_1).is_none()
        || tbs_cert.get_optional_asn1(ASN1_CONTEXT_2).is_none()
    {
        return ParsedTag::Failed;
    }
    let Some(Some(mut outer_extensions)) = tbs_cert.get_optional_asn1(ASN1_CONTEXT_3) else {
        // No extensions, or a parse error.
        return ParsedTag::Failed;
    };
    let Some(mut extensions) = outer_extensions.get_asn1(ASN1_SEQUENCE) else {
        return ParsedTag::Failed;
    };
    while extensions.remaining() > 0 {
        let Some(mut extension) = extensions.get_asn1(ASN1_SEQUENCE) else {
            return ParsedTag::Failed;
        };
        let Some(oid) = extension.get_asn1(ASN1_OBJECT) else {
            return ParsedTag::Failed;
        };
        if extension.peek_asn1_tag(ASN1_BOOLEAN) && extension.get_asn1(ASN1_BOOLEAN).is_none() {
            return ParsedTag::Failed;
        }
        let Some(contents) = extension.get_asn1(ASN1_OCTETSTRING) else {
            return ParsedTag::Failed;
        };
        if extension.remaining() != 0 {
            return ParsedTag::Failed;
        }
        if oid.span() == TAG_OID.as_slice() {
            return ParsedTag::Tag(contents.span());
        }
    }
    ParsedTag::Empty
}

/// `SetTagImpl`: returns an updated ContentInfo signedData PKCS#7 object with
/// `tag` in its last certificate, or `None` on error. An existing tag is
/// replaced.
pub fn set_tag_impl<'a, B: Bssl>(signed_data: &'a [u8], tag: &[u8]) -> Option<Vec<u8>> {
    let mut out = B::Cbb::new_builder();
    let mut content_info_in = cbs_from_span::<B>(signed_data);
    let mut content_info = content_info_in.get_asn1(ASN1_SEQUENCE)?;

    let ok = out.add_asn1(ASN1_SEQUENCE, |content_info_cbb| {
        // type
        if !copy_asn1(content_info_cbb, &mut content_info) {
            return false;
        }
        let Some(mut pkcs7) = content_info.get_asn1(ASN1_CONTEXT_0) else {
            return false;
        };
        content_info_cbb.add_asn1(ASN1_CONTEXT_0, |outer_pkcs7_cbb| {
            // See https://tools.ietf.org/html/rfc2315#section-9.1
            let Some(mut pkcs7_body) = pkcs7.get_asn1(ASN1_SEQUENCE) else {
                return false;
            };
            outer_pkcs7_cbb.add_asn1(ASN1_SEQUENCE, |pkcs7_cbb| {
                // version, digests, contentInfo
                for _ in 0..3 {
                    if !copy_asn1(pkcs7_cbb, &mut pkcs7_body) {
                        return false;
                    }
                }
                let Some(mut certs) = pkcs7_body.get_asn1(ASN1_CONTEXT_0) else {
                    return false;
                };
                let ok = pkcs7_cbb.add_asn1(ASN1_CONTEXT_0, |certs_cbb| {
                    // Copy the certificates, leaving out the last one. It is
                    // written back below unless it holds the old tag.
                    let mut last_cert: Option<B::Cbs<'a>> = None;
                    while certs.remaining() > 0 {
                        if let Some(previous) = &last_cert {
                            if !certs_cbb.add_bytes(previous.span()) {
                                return false;
                            }
                        }
                        let Some(element) = certs.get_asn1_element(ASN1_SEQUENCE) else {
                            return false;
                        };
                        last_cert = Some(element);
                    }
                    let Some(last_cert) = last_cert else {
                        return false;
                    };
                    // If there is no tag yet, the last certificate is kept.
                    if !matches!(parse_tag_impl::<B>(signed_data), ParsedTag::Tag(_))
                        && !certs_cbb.add_bytes(last_cert.span())
                    {
                        return false;
                    }
                    add_mock_certificate::<B>(certs_cbb, tag)
                });
                if !ok {
                    return false;
                }
                // Copy signerInfos from the input PKCS#7 structure.
                copy_asn1(pkcs7_cbb, &mut pkcs7_body) && pkcs7_body.remaining() == 0
            })
        })
    });
    if !ok {
        return None;
    }
    let mut ret = out.into_bytes();
    let padding = (8 - ret.len() % 8) % 8;
    ret.resize(ret.len() + padding, 0);
    Some(ret)
}

/// The DER-encoded OIDs and the public key point of the mock certificate.
const OID_SHA256_WITH_RSA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
const OID_EC_PUBLIC_KEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_P256: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const OID_SHA256_RSA_ENCRYPTION: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
/// An X9.62, uncompressed P-256 point where x = 0: 0x04, 32 zero bytes of x,
/// then the 32 bytes of y.
const PUBLIC_KEY_POINT: [u8; 65] = [
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x66, 0x48, 0x5c, 0x78, 0x0e, 0x2f, 0x83, 0xd7, 0x24, 0x33, 0xbd, 0x5d, 0x84, 0xa0, 0x6b,
    0xb6, 0x54, 0x1c, 0x2a, 0xf3, 0x1d, 0xae, 0x87, 0x17, 0x28, 0xbf, 0x85, 0x6a, 0x17, 0x4f, 0x93,
    0xf4,
];

/// Writes the mock certificate that carries `tag` into `certs_cbb`. It is the
/// last step of `SetTagImpl`, before the signerInfos are copied.
fn add_mock_certificate<B: Bssl>(certs_cbb: &mut B::Cbb, tag: &[u8]) -> bool {
    certs_cbb.add_asn1(ASN1_SEQUENCE, |cert| {
        cert.add_asn1(ASN1_SEQUENCE, |tbs_cert| {
            // version 3, because X.509 is off by one.
            let ok = tbs_cert.add_asn1(ASN1_CONTEXT_0, |version| version.add_asn1_uint64(2));
            if !ok || !tbs_cert.add_asn1_uint64(1) {
                return false;
            }
            // signature algorithm
            let ok = tbs_cert.add_asn1(ASN1_SEQUENCE, |sigalg| {
                sigalg.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&OID_SHA256_WITH_RSA))
                    && sigalg.add_asn1(ASN1_NULL, |_| true)
            });
            if !ok {
                return false;
            }
            // issuer
            if !add_name(tbs_cert, "Dummy issuer") {
                return false;
            }
            // validity
            let ok = tbs_cert.add_asn1(ASN1_SEQUENCE, |validity| {
                validity.add_asn1(ASN1_UTCTIME, |t| t.add_bytes(b"130101100000Z"))
                    && validity.add_asn1(ASN1_UTCTIME, |t| t.add_bytes(b"130401100000Z"))
            });
            if !ok {
                return false;
            }
            // subject
            if !add_name(tbs_cert, "Dummy certificate") {
                return false;
            }
            // subjectPublicKeyInfo
            let ok = tbs_cert.add_asn1(ASN1_SEQUENCE, |spki| {
                spki.add_asn1(ASN1_SEQUENCE, |key_params| {
                    key_params.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&OID_EC_PUBLIC_KEY))
                        && key_params.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&OID_P256))
                }) && spki.add_asn1(ASN1_BITSTRING, |public_key| {
                    // Zero unused bits in BITSTRING.
                    public_key.add_bytes(&[0]) && public_key.add_bytes(&PUBLIC_KEY_POINT)
                })
            });
            if !ok {
                return false;
            }
            // extensions: the tag, not critical.
            tbs_cert.add_asn1(ASN1_CONTEXT_3, |extensions_tag| {
                extensions_tag.add_asn1(ASN1_SEQUENCE, |extensions| {
                    extensions.add_asn1(ASN1_SEQUENCE, |extension| {
                        extension.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&TAG_OID))
                            && extension.add_asn1(ASN1_BOOLEAN, |flag| flag.add_bytes(&[0]))
                            && extension
                                .add_asn1(ASN1_OCTETSTRING, |tag_cbb| tag_cbb.add_bytes(tag))
                    })
                })
            })
        }) && cert.add_asn1(ASN1_SEQUENCE, |sigalg| {
            sigalg.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&OID_SHA256_RSA_ENCRYPTION))
                && sigalg.add_asn1(ASN1_NULL, |_| true)
        }) && cert.add_asn1(ASN1_BITSTRING, |signature| {
            // Dummy, 1-byte signature.
            signature.add_bytes(&[0, 0])
        })
    })
}

/// `AddName`: appends an X.500 Name with one commonName.
pub fn add_name<C: Cbb>(cbb: &mut C, common_name: &str) -> bool {
    // kCommonName is the DER-encoded OID for common names.
    const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];
    cbb.add_asn1(ASN1_SEQUENCE, |name| {
        name.add_asn1(ASN1_SET, |rdns| {
            rdns.add_asn1(ASN1_SEQUENCE, |rdn| {
                rdn.add_asn1(ASN1_OBJECT, |oid| oid.add_bytes(&COMMON_NAME))
                    && rdn.add_asn1(ASN1_UTF8STRING, |s| s.add_bytes(common_name.as_bytes()))
            })
        })
    })
}

/// `CopyASN1`: copies one ASN.1 element from `input` to `out`.
pub fn copy_asn1<'a, C: Cbs<'a>, O: Cbb>(out: &mut O, input: &mut C) -> bool {
    match input.get_any_asn1_element() {
        Some(element) => out.add_bytes(element.span()),
        None => false,
    }
}

/// `NewSectorFormat`: the parameters of a sector of an MSI file.
pub fn new_sector_format(sector_shift: u16) -> Option<SectorFormat> {
    let sector_size = 1usize.checked_shl(u32::from(sector_shift))?;
    if sector_size != 4096 && sector_size != 512 {
        // Unexpected msi sector shift.
        return None;
    }
    Some(SectorFormat {
        size: sector_size,
        ints: sector_size / 4,
    })
}

/// `IsLastInSector`: whether `index` is the last entry of a DIFAT sector. The
/// last entry is a pointer to the next DIFAT sector, or an end-of-chain marker.
/// It does not apply to the entries of the MSI header.
pub fn is_last_in_sector(format: &SectorFormat, index: usize) -> bool {
    index > NUM_DIFAT_HEADER_ENTRIES
        && format.ints != 0
        && (index - NUM_DIFAT_HEADER_ENTRIES + 1).is_multiple_of(format.ints)
}

/// `SectorFormat`: the parameters of an MSI file sector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectorFormat {
    /// The size of a sector in bytes: 512 for DLL v3 and 4096 for v4.
    pub size: usize,
    /// The number of int32s in a sector.
    pub ints: usize,
}

/// `MSIDirEntry`: a parsed MSI directory entry for a stream.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsiDirEntry {
    pub name: [u8; 64],
    pub num_name_bytes: u16,
    pub object_type: u8,
    pub color_flag: u8,
    pub left: u32,
    pub right: u32,
    pub child: u32,
    pub clsid: [u8; 16],
    pub state_flags: u32,
    pub create_time: u64,
    pub modify_time: u64,
    pub stream_first_sector: u32,
    pub stream_size: u64,
}

impl Default for MsiDirEntry {
    fn default() -> Self {
        MsiDirEntry {
            name: [0; 64],
            num_name_bytes: 0,
            object_type: 0,
            color_flag: 0,
            left: 0,
            right: 0,
            child: 0,
            clsid: [0; 16],
            state_flags: 0,
            create_time: 0,
            modify_time: 0,
            stream_first_sector: 0,
            stream_size: 0,
        }
    }
}

/// `MSIHeader`: a parsed MSI header.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MsiHeader {
    pub magic: [u8; 8],
    pub clsid: [u8; 16],
    pub minor_version: u16,
    pub dll_version: u16,
    pub byte_order: u16,
    pub sector_shift: u16,
    pub mini_sector_shift: u16,
    pub reserved: [u8; 6],
    pub num_dir_sectors: u32,
    pub num_fat_sectors: u32,
    pub first_dir_sector: u32,
    pub transaction_signature_number: u32,
    pub mini_stream_cutoff_size: u32,
    pub first_mini_fat_sector: u32,
    pub num_mini_fat_sectors: u32,
    pub first_difat_sector: u32,
    pub num_difat_sectors: u32,
}

/// `SignedDataDir`: the directory entry of the SignedData stream, and where it
/// was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignedDataDir {
    pub sig_dir_entry: MsiDirEntry,
    pub offset: u64,
    pub found: bool,
}

// ---------------------------------------------------------------------------
// Field-by-field reading and writing of the packed structures.
// ---------------------------------------------------------------------------

fn rd_bytes<const N: usize>(b: &[u8], at: usize) -> Option<[u8; N]> {
    let end = at.checked_add(N)?;
    <[u8; N]>::try_from(b.get(at..end)?).ok()
}

fn rd_u16(b: &[u8], at: usize) -> Option<u16> {
    rd_bytes::<2>(b, at).map(u16::from_le_bytes)
}

fn rd_u32(b: &[u8], at: usize) -> Option<u32> {
    rd_bytes::<4>(b, at).map(u32::from_le_bytes)
}

fn rd_u64(b: &[u8], at: usize) -> Option<u64> {
    rd_bytes::<8>(b, at).map(u64::from_le_bytes)
}

/// Writes `bytes` into `buf` at `at`. Returns `None` if they do not fit.
fn put_at(buf: &mut [u8], at: usize, bytes: &[u8]) -> Option<()> {
    let end = at.checked_add(bytes.len())?;
    buf.get_mut(at..end)?.copy_from_slice(bytes);
    Some(())
}

/// Reads an MSI header from its first 76 bytes.
fn decode_header(b: &[u8]) -> Option<MsiHeader> {
    Some(MsiHeader {
        magic: rd_bytes::<8>(b, 0)?,
        clsid: rd_bytes::<16>(b, 8)?,
        minor_version: rd_u16(b, 24)?,
        dll_version: rd_u16(b, 26)?,
        byte_order: rd_u16(b, 28)?,
        sector_shift: rd_u16(b, 30)?,
        mini_sector_shift: rd_u16(b, 32)?,
        reserved: rd_bytes::<6>(b, 34)?,
        num_dir_sectors: rd_u32(b, 40)?,
        num_fat_sectors: rd_u32(b, 44)?,
        first_dir_sector: rd_u32(b, 48)?,
        transaction_signature_number: rd_u32(b, 52)?,
        mini_stream_cutoff_size: rd_u32(b, 56)?,
        first_mini_fat_sector: rd_u32(b, 60)?,
        num_mini_fat_sectors: rd_u32(b, 64)?,
        first_difat_sector: rd_u32(b, 68)?,
        num_difat_sectors: rd_u32(b, 72)?,
    })
}

/// Writes an MSI header as its 76 bytes.
fn encode_header(h: &MsiHeader) -> Vec<u8> {
    let mut out = Vec::with_capacity(NUM_HEADER_CONTENT_BYTES);
    out.extend_from_slice(&h.magic);
    out.extend_from_slice(&h.clsid);
    out.extend_from_slice(&h.minor_version.to_le_bytes());
    out.extend_from_slice(&h.dll_version.to_le_bytes());
    out.extend_from_slice(&h.byte_order.to_le_bytes());
    out.extend_from_slice(&h.sector_shift.to_le_bytes());
    out.extend_from_slice(&h.mini_sector_shift.to_le_bytes());
    out.extend_from_slice(&h.reserved);
    out.extend_from_slice(&h.num_dir_sectors.to_le_bytes());
    out.extend_from_slice(&h.num_fat_sectors.to_le_bytes());
    out.extend_from_slice(&h.first_dir_sector.to_le_bytes());
    out.extend_from_slice(&h.transaction_signature_number.to_le_bytes());
    out.extend_from_slice(&h.mini_stream_cutoff_size.to_le_bytes());
    out.extend_from_slice(&h.first_mini_fat_sector.to_le_bytes());
    out.extend_from_slice(&h.num_mini_fat_sectors.to_le_bytes());
    out.extend_from_slice(&h.first_difat_sector.to_le_bytes());
    out.extend_from_slice(&h.num_difat_sectors.to_le_bytes());
    out
}

/// Reads a directory entry from its 128 bytes.
fn decode_dir_entry(b: &[u8]) -> Option<MsiDirEntry> {
    Some(MsiDirEntry {
        name: rd_bytes::<64>(b, 0)?,
        num_name_bytes: rd_u16(b, 64)?,
        object_type: *b.get(66)?,
        color_flag: *b.get(67)?,
        left: rd_u32(b, 68)?,
        right: rd_u32(b, 72)?,
        child: rd_u32(b, 76)?,
        clsid: rd_bytes::<16>(b, 80)?,
        state_flags: rd_u32(b, 96)?,
        create_time: rd_u64(b, 100)?,
        modify_time: rd_u64(b, 108)?,
        stream_first_sector: rd_u32(b, 116)?,
        stream_size: rd_u64(b, 120)?,
    })
}

/// Writes a directory entry as its 128 bytes.
fn encode_dir_entry(e: &MsiDirEntry) -> Vec<u8> {
    let mut out = Vec::with_capacity(NUM_DIR_ENTRY_BYTES);
    out.extend_from_slice(&e.name);
    out.extend_from_slice(&e.num_name_bytes.to_le_bytes());
    out.push(e.object_type);
    out.push(e.color_flag);
    out.extend_from_slice(&e.left.to_le_bytes());
    out.extend_from_slice(&e.right.to_le_bytes());
    out.extend_from_slice(&e.child.to_le_bytes());
    out.extend_from_slice(&e.clsid);
    out.extend_from_slice(&e.state_flags.to_le_bytes());
    out.extend_from_slice(&e.create_time.to_le_bytes());
    out.extend_from_slice(&e.modify_time.to_le_bytes());
    out.extend_from_slice(&e.stream_first_sector.to_le_bytes());
    out.extend_from_slice(&e.stream_size.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// PEBinary.
// ---------------------------------------------------------------------------

/// `PEBinary`: a Windows PE binary, which carries a tag outside of the signed
/// area. The binary is borrowed, as the C++ keeps a span of it.
pub struct PeBinary<'a, B: Bssl> {
    /// `binary_`: the whole input binary.
    binary: &'a [u8],
    /// `content_info_`: the `WIN_CERTIFICATE` structure contents.
    content_info: &'a [u8],
    /// `tag_`: the embedded tag, or `None` if there is none.
    tag: Option<Vec<u8>>,
    /// `attr_cert_offset_`: where the `WIN_CERTIFICATE` structure appears.
    attr_cert_offset: usize,
    /// `certs_size_offset_`: where the u32le size of the structure is in an
    /// `IMAGE_DATA_DIRECTORY`.
    certs_size_offset: usize,
    _bssl: PhantomData<B>,
}

impl<'a, B: Bssl> Default for PeBinary<'a, B> {
    fn default() -> Self {
        PeBinary {
            binary: &[],
            content_info: &[],
            tag: None,
            attr_cert_offset: 0,
            certs_size_offset: 0,
            _bssl: PhantomData,
        }
    }
}

impl<'a, B: Bssl> Clone for PeBinary<'a, B> {
    fn clone(&self) -> Self {
        PeBinary {
            binary: self.binary,
            content_info: self.content_info,
            tag: self.tag.clone(),
            attr_cert_offset: self.attr_cert_offset,
            certs_size_offset: self.certs_size_offset,
            _bssl: PhantomData,
        }
    }
}

impl<'a, B: Bssl> PeBinary<'a, B> {
    /// `PEBinary::Parse`: parses a signed Windows PE binary.
    pub fn parse(binary: &'a [u8]) -> Option<Box<Self>> {
        // kPEHeaderOffsetOffset is the offset of the offset of the PE header.
        const PE_HEADER_OFFSET_OFFSET: usize = 0x3c;
        const PE_MAGIC: u32 = 0x4550; // "PE\x00\x00"
                                      // A subset of the COFF "characteristic" flags.
        const COFF_CHARACTERISTIC_EXECUTABLE_IMAGE: u16 = 2;
        const COFF_CHARACTERISTIC_DLL: u16 = 0x2000;
        const PE32_MAGIC: u16 = 0x10b;
        const PE32_PLUS_MAGIC: u16 = 0x20b;
        const CERTIFICATE_TABLE_INDEX: usize = 4;
        const FILE_HEADER_SIZE: usize = 20;

        let bin = cbs_from_span::<B>(binary);
        let mut bin_for_offset = bin.clone();
        let mut bin_for_header = bin.clone();

        // See the IMAGE_FILE_HEADER structure.
        if !bin_for_offset.skip(PE_HEADER_OFFSET_OFFSET) {
            return None;
        }
        let pe_offset = bin_for_offset.get_u32le()?;
        if !bin_for_header.skip(usize::try_from(pe_offset).ok()?) {
            return None;
        }
        let pe_magic = bin_for_header.get_u32le()?;
        if pe_magic != PE_MAGIC {
            return None;
        }
        if !bin_for_header.skip(16) {
            return None;
        }
        let size_of_optional_header = bin_for_header.get_u16le()?;
        let characteristics = bin_for_header.get_u16le()?;
        if characteristics & COFF_CHARACTERISTIC_EXECUTABLE_IMAGE == 0
            || characteristics & COFF_CHARACTERISTIC_DLL != 0
        {
            return None;
        }
        // See the IMAGE_OPTIONAL_HEADER structure.
        let mut optional_header = bin_for_header.get_bytes(usize::from(size_of_optional_header))?;
        let optional_header_magic = optional_header.get_u16le()?;

        let (address_size, extra_header_bytes) = match optional_header_magic {
            PE32_PLUS_MAGIC => (8usize, 0usize),
            // PE32 has one more field in the optional header.
            PE32_MAGIC => (4usize, 4usize),
            _ => return None,
        };

        // Skip the Windows-specific fields up to the number of data directory
        // entries.
        let to_skip = 22 + extra_header_bytes + address_size + 40 + address_size * 4 + 4;
        if !optional_header.skip(to_skip) {
            return None;
        }
        let num_directory_entries = optional_header.get_u32le()?;
        if num_directory_entries > 4096
            || (num_directory_entries as usize) <= CERTIFICATE_TABLE_INDEX
        {
            return None;
        }
        if !optional_header.skip(CERTIFICATE_TABLE_INDEX * 8) {
            return None;
        }
        // See the IMAGE_DATA_DIRECTORY structure.
        let cert_entry_virtual_addr = optional_header.get_u32le()?;
        let cert_entry_size = optional_header.get_u32le()?;
        let va = cert_entry_virtual_addr as usize;
        let size = cert_entry_size as usize;
        match va.checked_add(size) {
            Some(end) if end == bin.remaining() => {}
            _ => return None,
        }

        let mut bin_for_certs = bin.clone();
        if !bin_for_certs.skip(va) {
            return None;
        }
        let mut certs = bin_for_certs.get_bytes(size)?;

        // See the WIN_CERTIFICATE structure.
        let expected_certs_len = certs.remaining();
        let certs_len = certs.get_u32le()?;
        if certs_len as usize != expected_certs_len {
            return None;
        }
        let revision = certs.get_u16le()?;
        if revision != ATTRIBUTE_CERTIFICATE_REVISION {
            return None;
        }
        let certs_type = certs.get_u16le()?;
        if certs_type != ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA {
            return None;
        }
        let signed_data = certs.get_asn1_element(ASN1_SEQUENCE)?;

        let mut ret = Box::new(PeBinary::<'a, B>::default());
        // Sum of the file header, the optional header and the fields above, as
        // the C++ computes it. A negative result is an error.
        let certs_size_offset = (pe_offset as usize)
            .checked_add(4)?
            .checked_add(FILE_HEADER_SIZE)?
            .checked_add(usize::from(size_of_optional_header))?
            .checked_sub(8 * (num_directory_entries as usize - CERTIFICATE_TABLE_INDEX))?
            .checked_add(4)?;
        ret.certs_size_offset = certs_size_offset;

        // Check that the offset is right: the size is read again from there.
        let mut bin_for_check = bin.clone();
        if !bin_for_check.skip(certs_size_offset) {
            return None;
        }
        let cert_entry_size_duplicate = bin_for_check.get_u32le()?;
        if cert_entry_size_duplicate != cert_entry_size {
            return None;
        }

        ret.binary = binary;
        ret.content_info = signed_data.span();
        ret.attr_cert_offset = va;
        if !ret.parse_tag() {
            return None;
        }
        Some(ret)
    }

    /// `ParseTag`: sets `tag` from the signed data. Returns `false` on a parse
    /// error.
    fn parse_tag(&mut self) -> bool {
        match parse_tag_impl::<B>(self.content_info) {
            ParsedTag::Failed => false,
            ParsedTag::Empty => true,
            ParsedTag::Tag(tag) => {
                self.tag = Some(tag.to_vec());
                true
            }
        }
    }
}

impl<'a, B: Bssl> BinaryInterface for PeBinary<'a, B> {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }

    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>> {
        let signed_data = set_tag_impl::<B>(self.content_info, tag)?;

        // The WIN_CERTIFICATE header: length, revision and type.
        const SIZEOF_WIN_CERTIFICATE_HEADER: usize = 8;
        let certs_size = u32::try_from(
            signed_data
                .len()
                .checked_add(SIZEOF_WIN_CERTIFICATE_HEADER)?,
        )
        .ok()?;
        let mut header = [0u8; SIZEOF_WIN_CERTIFICATE_HEADER];
        put_at(&mut header, 0, &certs_size.to_le_bytes())?;
        put_at(
            &mut header,
            4,
            &ATTRIBUTE_CERTIFICATE_REVISION.to_le_bytes(),
        )?;
        put_at(
            &mut header,
            6,
            &ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA.to_le_bytes(),
        )?;

        // `attr_cert_offset` lies inside `binary` by construction in `parse`.
        let prefix = self.binary.get(..self.attr_cert_offset)?;
        let total = self
            .attr_cert_offset
            .checked_add(usize::try_from(certs_size).ok()?)?;
        let mut ret = Vec::with_capacity(total);
        ret.extend_from_slice(prefix);
        ret.extend_from_slice(&header);
        ret.extend_from_slice(&signed_data);

        // Write the new length into the IMAGE_DATA_DIRECTORY.
        put_at(&mut ret, self.certs_size_offset, &certs_size.to_le_bytes())?;
        Some(ret)
    }
}

// ---------------------------------------------------------------------------
// MSIBinary.
// ---------------------------------------------------------------------------

/// `MSIBinary`: an MSI file, which carries a tag outside of the signed area.
pub struct MsiBinary<B: Bssl> {
    /// `header_bytes_`: the 512 bytes of the header.
    header_bytes: Vec<u8>,
    /// `header_`: the parsed header.
    header: MsiHeader,
    /// `sector_format_`.
    sector_format: SectorFormat,
    /// `contents_`: the file without its header sector.
    contents: Vec<u8>,
    /// `sig_dir_offset_`: the offset of the SignedData directory entry in
    /// `contents_`.
    sig_dir_offset: u64,
    /// `sig_dir_entry_`: the SignedData directory entry.
    sig_dir_entry: MsiDirEntry,
    /// `signed_data_bytes_`: the PKCS#7 SignedData in DER form.
    signed_data_bytes: Vec<u8>,
    /// `fat_entries_`: a copy of the FAT entries.
    fat_entries: Vec<u32>,
    /// `difat_entries_`: a copy of the DIFAT entries.
    difat_entries: Vec<u32>,
    /// `difat_sectors_`: the DIFAT sectors beyond the header, if any.
    difat_sectors: Vec<u32>,
    /// `tag_`: the parsed tag, if any.
    tag: Option<Vec<u8>>,
    _bssl: PhantomData<B>,
}

impl<B: Bssl> Default for MsiBinary<B> {
    fn default() -> Self {
        MsiBinary {
            header_bytes: Vec::new(),
            header: MsiHeader::default(),
            sector_format: SectorFormat::default(),
            contents: Vec::new(),
            sig_dir_offset: 0,
            sig_dir_entry: MsiDirEntry::default(),
            signed_data_bytes: Vec::new(),
            fat_entries: Vec::new(),
            difat_entries: Vec::new(),
            difat_sectors: Vec::new(),
            tag: None,
            _bssl: PhantomData,
        }
    }
}

impl<B: Bssl> Clone for MsiBinary<B> {
    fn clone(&self) -> Self {
        MsiBinary {
            header_bytes: self.header_bytes.clone(),
            header: self.header,
            sector_format: self.sector_format,
            contents: self.contents.clone(),
            sig_dir_offset: self.sig_dir_offset,
            sig_dir_entry: self.sig_dir_entry,
            signed_data_bytes: self.signed_data_bytes.clone(),
            fat_entries: self.fat_entries.clone(),
            difat_entries: self.difat_entries.clone(),
            difat_sectors: self.difat_sectors.clone(),
            tag: self.tag.clone(),
            _bssl: PhantomData,
        }
    }
}

/// `FirstFreeFatEntry` for a list of entries: the index of the first entry of
/// the run of free entries at the end. It is the length if there is none.
fn first_free_fat_entry_in(entries: &[u32]) -> usize {
    let mut first_free_index = entries.len();
    while first_free_index > 0 && entries.get(first_free_index - 1) == Some(&FAT_FREE_SECTOR) {
        first_free_index -= 1;
    }
    first_free_index
}

/// Reads `ReadStream`'s chain of sectors from `contents`, following `fat`.
///
/// `sector_size` is the size of one sector in `contents`. If `free_data` is
/// set, the bytes that were read are zeroed, and their FAT entries are freed.
/// An error gives an empty result, as the C++ does.
fn read_chain(
    fat: &mut [u32],
    contents: &mut [u8],
    sector_size: u64,
    start: u32,
    stream_size: u64,
    free_data: bool,
) -> Vec<u8> {
    let capacity = usize::try_from(stream_size)
        .unwrap_or(usize::MAX)
        .min(contents.len());
    let mut stream = Vec::with_capacity(capacity);
    let mut sector = start;
    let mut size = stream_size;
    // A chain visits each sector at most once. A longer chain is a cycle.
    let mut sectors_read = 0usize;
    while size > 0 {
        if sector == FAT_END_OF_CHAIN || sector == FAT_FREE_SECTOR {
            // Ran out of sectors in copying the stream.
            return Vec::new();
        }
        sectors_read += 1;
        if sectors_read > fat.len() {
            return Vec::new();
        }
        let n = size.min(sector_size);
        let Some(begin) = sector_size
            .checked_mul(u64::from(sector))
            .and_then(|o| usize::try_from(o).ok())
        else {
            return Vec::new();
        };
        let Some(end) = usize::try_from(n).ok().and_then(|n| begin.checked_add(n)) else {
            return Vec::new();
        };
        let Some(bytes) = contents.get(begin..end) else {
            return Vec::new();
        };
        stream.extend_from_slice(bytes);
        size -= n;

        // Zero the bytes that were read, if requested.
        if free_data {
            if let Some(bytes) = contents.get_mut(begin..end) {
                bytes.fill(0);
            }
        }
        // Find the next sector, then free the FAT entry of this one.
        let old = sector as usize;
        let Some(&next) = fat.get(old) else {
            return Vec::new();
        };
        sector = next;
        if free_data {
            if let Some(entry) = fat.get_mut(old) {
                *entry = FAT_FREE_SECTOR;
            }
        }
    }
    stream
}

impl<B: Bssl> MsiBinary<B> {
    /// `MSIBinary::Parse`: parses the header, the directory entry of the
    /// SignedData and the SignedData itself.
    pub fn parse(file_contents: &[u8]) -> Option<Box<Self>> {
        if file_contents.len() < NUM_HEADER_TOTAL_BYTES as usize {
            // MSI file is too short to contain the header.
            return None;
        }
        let mut msi = Box::new(MsiBinary::<B>::default());
        msi.header_bytes = file_contents
            .get(..NUM_HEADER_TOTAL_BYTES as usize)?
            .to_vec();
        msi.header = decode_header(msi.header_bytes.get(..NUM_HEADER_CONTENT_BYTES)?)?;
        let magic = msi.header.magic;
        let clsid = msi.header.clsid;
        if magic != MSI_HEADER_SIGNATURE || clsid != MSI_HEADER_CLSID {
            // Not an msi file.
            return None;
        }
        let sector_format = new_sector_format(msi.header.sector_shift)?;
        msi.sector_format = sector_format;
        if file_contents.len() < sector_format.size {
            // MSI file is too short to contain a full header sector.
            return None;
        }
        msi.contents = file_contents.get(sector_format.size..)?.to_vec();

        // The DIFAT entries must be read before the FAT entries.
        if !msi.populate_difat_entries() || !msi.populate_fat_entries() {
            return None;
        }
        // The signature directory entry must be read before the signed data.
        if !msi.populate_signature_dir_entry() {
            return None;
        }
        msi.populate_signed_data();
        if !msi.parse_tag() {
            return None;
        }
        Some(msi)
    }

    /// `ReadStream`. Reads the stream that starts at `start`, following the
    /// FAT, or the mini FAT for streams shorter than the cutoff.
    ///
    /// The name of the stream, which the C++ takes for its messages, is not
    /// used here.
    fn read_stream(
        &mut self,
        start: u32,
        stream_size: u64,
        force_fat: bool,
        free_data: bool,
    ) -> Vec<u8> {
        if !force_fat && stream_size < MINI_STREAM_CUTOFF_SIZE as u64 {
            // Load the mini FAT, then the mini stream from the root entry.
            let mini_fat_start = self.header.first_mini_fat_sector;
            let mini_fat_size =
                u64::from(self.header.num_mini_fat_sectors) * self.sector_format.size as u64;
            let mini_fat_bytes = self.read_stream(mini_fat_start, mini_fat_size, true, false);
            let mut mini_fat: Vec<u32> = mini_fat_bytes
                .chunks_exact(4)
                .filter_map(|c| <[u8; 4]>::try_from(c).ok().map(u32::from_le_bytes))
                .collect();

            // The root directory entry is entry zero of the first directory
            // sector.
            let Some(root_offset) = u64::from(self.header.first_dir_sector)
                .checked_mul(self.sector_format.size as u64)
                .and_then(|o| usize::try_from(o).ok())
            else {
                return Vec::new();
            };
            let Some(root) = self
                .contents
                .get(root_offset..)
                .and_then(|s| s.get(..NUM_DIR_ENTRY_BYTES))
                .and_then(decode_dir_entry)
            else {
                return Vec::new();
            };
            let mut mini_contents =
                self.read_stream(root.stream_first_sector, root.stream_size, true, false);
            return read_chain(
                &mut mini_fat,
                &mut mini_contents,
                MINI_STREAM_SECTOR_SIZE as u64,
                start,
                stream_size,
                free_data,
            );
        }

        // Take the FAT and the contents out of self, so both can be changed
        // while the chain is read. They are put back afterwards.
        let mut fat = std::mem::take(&mut self.fat_entries);
        let mut contents = std::mem::take(&mut self.contents);
        let stream = read_chain(
            &mut fat,
            &mut contents,
            self.sector_format.size as u64,
            start,
            stream_size,
            free_data,
        );
        self.fat_entries = fat;
        self.contents = contents;
        stream
    }

    /// `PopulateFatEntries`: copies the FAT sectors that the DIFAT lists. The
    /// result is `false` if a sector lies outside the file.
    fn populate_fat_entries(&mut self) -> bool {
        let mut fat_entries = Vec::new();
        let sector_size = self.sector_format.size as u64;
        for (i, &sector) in self.difat_entries.iter().enumerate() {
            // The last entry in a DIFAT sector is a chaining entry.
            if sector == FAT_FREE_SECTOR
                || sector == FAT_END_OF_CHAIN
                || is_last_in_sector(&self.sector_format, i)
            {
                continue;
            }
            let Some(offset) = sector_size
                .checked_mul(u64::from(sector))
                .and_then(|o| usize::try_from(o).ok())
            else {
                return false;
            };
            for j in 0..self.sector_format.ints {
                let Some(entry) = offset
                    .checked_add(j * 4)
                    .and_then(|at| rd_u32(&self.contents, at))
                else {
                    return false;
                };
                fat_entries.push(entry);
            }
        }
        self.fat_entries = fat_entries;
        true
    }

    /// `PopulateDifatEntries`: copies the DIFAT. The first 109 entries come
    /// from the header. The rest come from the DIFAT sectors. The result is
    /// `false` on a sector outside the file, or on more DIFAT sectors than the
    /// file has sectors.
    fn populate_difat_entries(&mut self) -> bool {
        let mut difat_entries = Vec::with_capacity(NUM_DIFAT_HEADER_ENTRIES);
        for i in 0..NUM_DIFAT_HEADER_ENTRIES {
            let Some(entry) = rd_u32(&self.header_bytes, NUM_HEADER_CONTENT_BYTES + i * 4) else {
                return false;
            };
            difat_entries.push(entry);
        }
        let num_difat_sectors = self.header.num_difat_sectors;
        let sectors_in_file = self.contents.len() / self.sector_format.size.max(1);
        if num_difat_sectors as usize > sectors_in_file {
            return false;
        }
        let sector_size = self.sector_format.size as u64;
        let mut difat_sectors = Vec::with_capacity(num_difat_sectors as usize);
        for i in 0..num_difat_sectors {
            let sector = if i == 0 {
                self.header.first_difat_sector
            } else {
                match difat_entries.last() {
                    Some(&last) => last,
                    None => return false,
                }
            };
            difat_sectors.push(sector);
            let Some(start) = sector_size
                .checked_mul(u64::from(sector))
                .and_then(|o| usize::try_from(o).ok())
            else {
                return false;
            };
            for j in 0..self.sector_format.ints {
                let Some(entry) = start
                    .checked_add(j * 4)
                    .and_then(|at| rd_u32(&self.contents, at))
                else {
                    return false;
                };
                difat_entries.push(entry);
            }
        }
        self.difat_entries = difat_entries;
        self.difat_sectors = difat_sectors;
        true
    }

    /// `SignedDataDirFromSector`: the SignedData directory entry in the given
    /// directory sector, if it is there.
    fn signed_data_dir_from_sector(&self, dir_sector: u64) -> SignedDataDir {
        let sector_size = self.sector_format.size as u64;
        for i in 0..sector_size / NUM_DIR_ENTRY_BYTES as u64 {
            let Some(offset) = dir_sector
                .checked_mul(sector_size)
                .and_then(|o| o.checked_add(i * NUM_DIR_ENTRY_BYTES as u64))
                .and_then(|o| usize::try_from(o).ok())
            else {
                return SignedDataDir::default();
            };
            let Some(bytes) = self
                .contents
                .get(offset..)
                .and_then(|s| s.get(..NUM_DIR_ENTRY_BYTES))
            else {
                return SignedDataDir::default();
            };
            let Some(entry) = decode_dir_entry(bytes) else {
                return SignedDataDir::default();
            };
            // A name length above 64 cannot match.
            let name_len = usize::from(entry.num_name_bytes);
            if entry.name.get(..name_len) == Some(SIGNATURE_NAME.as_slice()) {
                return SignedDataDir {
                    sig_dir_entry: entry,
                    offset: offset as u64,
                    found: true,
                };
            }
        }
        SignedDataDir::default()
    }

    /// `PopulateSignatureDirEntry`: finds the SignedData directory entry in
    /// the chain of directory sectors. The result is `false` if it is not
    /// there.
    fn populate_signature_dir_entry(&mut self) -> bool {
        let mut dir_sector = u64::from(self.header.first_dir_sector);
        // A directory chain visits each FAT entry at most once.
        let mut sectors_read = 0usize;
        loop {
            let found = self.signed_data_dir_from_sector(dir_sector);
            if found.found {
                self.sig_dir_entry = found.sig_dir_entry;
                self.sig_dir_offset = found.offset;
                return true;
            }
            // Not in this sector: go to the next directory sector.
            sectors_read += 1;
            if sectors_read > self.fat_entries.len() {
                return false;
            }
            let Some(&next) = usize::try_from(dir_sector)
                .ok()
                .and_then(|s| self.fat_entries.get(s))
            else {
                return false;
            };
            if next == FAT_END_OF_CHAIN {
                // The signature stream is not in the MSI file.
                return false;
            }
            dir_sector = u64::from(next);
        }
    }

    /// `PopulateSignedData`: reads the SignedData stream.
    fn populate_signed_data(&mut self) {
        let sig = self.sig_dir_entry;
        let first_sector = sig.stream_first_sector;
        let stream_size = if self.header.dll_version != 3 {
            sig.stream_size
        } else {
            sig.stream_size & 0x7FFF_FFFF
        };
        self.signed_data_bytes = self.read_stream(first_sector, stream_size, false, true);
    }

    /// `AssignDifatEntry`: stores `fat_sector` at the end of the DIFAT list.
    fn assign_difat_entry(&mut self, fat_sector: u64) {
        self.ensure_free_difat_entry();
        // Find the first free entry at the end of the list.
        let mut i = self.difat_entries.len() - 1;
        // The loop stops at a free entry, which `ensure_free_difat_entry`
        // guarantees to exist.
        while i >= 1 {
            let prev = i - 1;
            let skip_prev = self.difat_entries[prev] == FAT_FREE_SECTOR
                || (is_last_in_sector(&self.sector_format, prev)
                    && prev >= 1
                    && self.difat_entries[prev - 1] == FAT_FREE_SECTOR);
            if !skip_prev {
                break;
            }
            i -= 1;
        }
        self.difat_entries[i] = fat_sector as u32;
    }

    /// `EnsureFreeDifatEntry`: ensures that there is a free entry at the end
    /// of the DIFAT list.
    ///
    /// # Panics
    ///
    /// Panics if the DIFAT list is empty. The list always holds the 109
    /// entries of the header, so this is an invariant of the code.
    fn ensure_free_difat_entry(&mut self) {
        assert!(
            self.difat_entries.len() >= NUM_DIFAT_HEADER_ENTRIES,
            "the DIFAT list holds the entries of the header"
        );
        let mut i = self.difat_entries.len() - 1;
        if self.difat_entries[i] == FAT_END_OF_CHAIN {
            i -= 1;
        }
        if self.difat_entries[i] == FAT_FREE_SECTOR {
            return;
        }
        let old_difat_tail = self.difat_entries.len() - 1;
        // Allocate another DIFAT sector.
        let ints = self.sector_format.ints;
        self.difat_entries
            .resize(self.difat_entries.len() + ints, FAT_FREE_SECTOR);
        if let Some(last) = self.difat_entries.last_mut() {
            *last = FAT_END_OF_CHAIN;
        }
        // Assign the new DIFAT sector in the FAT.
        let sector = self.ensure_free_fat_entries(1);
        if let Some(entry) = self.fat_entries.get_mut(sector) {
            *entry = FAT_DIF_SECTOR;
        }
        // The next-sector pointer is in the header, or in the previous sector.
        if self.header.num_difat_sectors == 0 {
            self.header.first_difat_sector = sector as u32;
        } else {
            self.difat_entries[old_difat_tail] = sector as u32;
        }
        self.header.num_difat_sectors = self.header.num_difat_sectors.saturating_add(1);
        self.difat_sectors.push(sector as u32);
    }

    /// `FirstFreeFatEntry`: see [`first_free_fat_entry_in`].
    fn first_free_fat_entry(&self) -> usize {
        first_free_fat_entry_in(&self.fat_entries)
    }

    /// `EnsureFreeFatEntries`: ensures that there are at least `n` free
    /// entries at the end of the FAT. Returns the first of them.
    fn ensure_free_fat_entries(&mut self, n: usize) -> usize {
        loop {
            let size_fat = self.fat_entries.len();
            let first_free_index = self.first_free_fat_entry();
            if size_fat - first_free_index >= n {
                // There were already enough free sectors.
                return first_free_index;
            }
            // Append another FAT sector.
            let ints = self.sector_format.ints;
            self.fat_entries.resize(size_fat + ints, FAT_FREE_SECTOR);
            // Do not change the order of these calls: `assign_difat_entry`
            // may change the list that `first_free_index` was taken from.
            if let Some(entry) = self.fat_entries.get_mut(first_free_index) {
                *entry = FAT_FAT_SECTOR;
            }
            self.assign_difat_entry(first_free_index as u64);
            self.header.num_fat_sectors = self.header.num_fat_sectors.saturating_add(1);
        }
    }

    /// `BuildBinary`: builds an MSI image from the current one, with
    /// `signed_data` as the SignedData stream. Returns an empty vector on
    /// error.
    fn build_binary(&mut self, signed_data: &[u8]) -> Vec<u8> {
        if signed_data.len() < MINI_STREAM_CUTOFF_SIZE {
            // Writing SignedData less than 4096 bytes is not supported.
            return Vec::new();
        }
        let size = self.sector_format.size;
        let ints = self.sector_format.ints;
        // Ensure enough free FAT entries for the signed data.
        let num_signed_data_sectors = signed_data.len().div_ceil(size);
        let first_signed_data_sector = self.ensure_free_fat_entries(num_signed_data_sectors);

        // Allocate the sectors in a copy of the FAT entries.
        let mut new_fat_entries = self.fat_entries.clone();
        for i in 0..num_signed_data_sectors - 1 {
            let Some(entry) = new_fat_entries.get_mut(first_signed_data_sector + i) else {
                return Vec::new();
            };
            *entry = (first_signed_data_sector + i + 1) as u32;
        }
        let Some(last) =
            new_fat_entries.get_mut(first_signed_data_sector + num_signed_data_sectors - 1)
        else {
            return Vec::new();
        };
        *last = FAT_END_OF_CHAIN;

        // The directory entry of the SignedData, with the new location and size.
        let mut new_sig_dir_entry = self.sig_dir_entry;
        new_sig_dir_entry.stream_first_sector = first_signed_data_sector as u32;
        new_sig_dir_entry.stream_size = signed_data.len() as u64;

        let signed_data_offset = first_signed_data_sector * size;
        let new_contents_size = size * first_free_fat_entry_in(&new_fat_entries);
        let mut binary = vec![0u8; size + new_contents_size];

        // The header sector: the header, then the first DIFAT entries.
        {
            let Some(header_sector) = binary.get_mut(..size) else {
                return Vec::new();
            };
            if put_at(header_sector, 0, &encode_header(&self.header)).is_none() {
                return Vec::new();
            }
            for (i, entry) in self
                .difat_entries
                .iter()
                .take(NUM_DIFAT_HEADER_ENTRIES)
                .enumerate()
            {
                let at = NUM_HEADER_CONTENT_BYTES + i * 4;
                if put_at(header_sector, at, &entry.to_le_bytes()).is_none() {
                    return Vec::new();
                }
            }
        }

        // The sectors after the header sector.
        // CHECK_GT in the C++. A failure gives an empty result here.
        if new_contents_size <= signed_data_offset + signed_data.len() {
            return Vec::new();
        }
        let Some(new_contents) = binary.get_mut(size..) else {
            return Vec::new();
        };
        // The contents up to the signed data, then the new directory entry.
        let Some(prefix) = self.contents.get(..signed_data_offset) else {
            return Vec::new();
        };
        if put_at(new_contents, 0, prefix).is_none() {
            return Vec::new();
        }
        let sig_bytes = encode_dir_entry(&new_sig_dir_entry);
        let Ok(sig_dir_offset) = usize::try_from(self.sig_dir_offset) else {
            return Vec::new();
        };
        if put_at(new_contents, sig_dir_offset, &sig_bytes).is_none() {
            return Vec::new();
        }

        // The DIFAT sectors, if the file has more than the header can list.
        for (i, &sector) in self.difat_sectors.iter().enumerate() {
            let index = NUM_DIFAT_HEADER_ENTRIES + i * ints;
            let offset = sector as usize * size;
            for j in 0..ints {
                let Some(entry) = self.difat_entries.get(index + j) else {
                    return Vec::new();
                };
                if put_at(new_contents, offset + j * 4, &entry.to_le_bytes()).is_none() {
                    return Vec::new();
                }
            }
        }

        // The FAT sectors, from the modified copy.
        let mut index = 0usize;
        for (i, &sector) in self.difat_entries.iter().enumerate() {
            if sector != FAT_FREE_SECTOR
                && sector != FAT_END_OF_CHAIN
                && !is_last_in_sector(&self.sector_format, i)
            {
                let offset = sector as usize * size;
                for j in 0..ints {
                    let Some(entry) = new_fat_entries.get(index + j) else {
                        return Vec::new();
                    };
                    if put_at(new_contents, offset + j * 4, &entry.to_le_bytes()).is_none() {
                        return Vec::new();
                    }
                }
                index += ints;
            }
        }

        // The signed data. Its sectors are contiguous, and the rest of the
        // binary is zero.
        if put_at(new_contents, signed_data_offset, signed_data).is_none() {
            return Vec::new();
        }
        binary
    }

    /// `ParseTag`: sets `tag` from the signed data. Returns `false` on a parse
    /// error. A missing tag is not an error.
    fn parse_tag(&mut self) -> bool {
        match parse_tag_impl::<B>(&self.signed_data_bytes) {
            ParsedTag::Failed => false,
            ParsedTag::Empty => true,
            ParsedTag::Tag(tag) => {
                self.tag = Some(tag.to_vec());
                true
            }
        }
    }
}

impl<B: Bssl> BinaryInterface for MsiBinary<B> {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }

    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>> {
        let signed_data = set_tag_impl::<B>(&self.signed_data_bytes, tag)?;
        // BuildBinary returns an empty vector on error, and that is returned
        // as the value, as the C++ does.
        Some(self.build_binary(&signed_data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cursor of the test library is `Infallible`: it has no values, so no
    /// cursor is ever made. The tests below only use the structures and the
    /// FAT code.
    impl<'a> Cbs<'a> for std::convert::Infallible {
        fn from_span(_data: &'a [u8]) -> Self {
            panic!("the test library has no cursors")
        }
        fn span(&self) -> &'a [u8] {
            match *self {}
        }
        fn remaining(&self) -> usize {
            match *self {}
        }
        fn skip(&mut self, _n: usize) -> bool {
            match *self {}
        }
        fn get_u16le(&mut self) -> Option<u16> {
            match *self {}
        }
        fn get_u32le(&mut self) -> Option<u32> {
            match *self {}
        }
        fn get_bytes(&mut self, _n: usize) -> Option<Self> {
            match *self {}
        }
        fn get_asn1(&mut self, _tag: u8) -> Option<Self> {
            match *self {}
        }
        fn get_asn1_element(&mut self, _tag: u8) -> Option<Self> {
            match *self {}
        }
        fn get_any_asn1_element(&mut self) -> Option<Self> {
            match *self {}
        }
        fn get_optional_asn1(&mut self, _tag: u8) -> Option<Option<Self>> {
            match *self {}
        }
        fn peek_asn1_tag(&self, _tag: u8) -> bool {
            match *self {}
        }
    }

    /// A builder that is never run.
    enum NoCbb {}

    impl Cbb for NoCbb {
        fn new_builder() -> Self {
            panic!("the test library has no builders")
        }
        fn add_bytes(&mut self, _bytes: &[u8]) -> bool {
            match *self {}
        }
        fn add_asn1<F: FnOnce(&mut Self) -> bool>(&mut self, _tag: u8, _f: F) -> bool {
            match *self {}
        }
        fn into_bytes(self) -> Vec<u8> {
            match self {}
        }
    }

    struct NoBssl;

    impl Bssl for NoBssl {
        type Cbs<'a> = std::convert::Infallible;
        type Cbb = NoCbb;
    }

    /// `GetMsiBinary`: an MSI image with dll version 4 and 4096-byte sectors,
    /// with the given FAT and DIFAT. There are DIFAT sectors only if the DIFAT
    /// has more than 109 entries.
    fn get_msi_binary_for_test(fat: Vec<u32>, difat: Vec<u32>) -> MsiBinary<NoBssl> {
        let n = if difat.len() > NUM_DIFAT_HEADER_ENTRIES {
            (difat.len() - NUM_DIFAT_HEADER_ENTRIES - 1) / 1024 + 1
        } else {
            0
        };
        MsiBinary::<NoBssl> {
            header: MsiHeader {
                dll_version: 4,
                sector_shift: 12,
                num_difat_sectors: n as u32,
                ..MsiHeader::default()
            },
            sector_format: SectorFormat {
                size: 4096,
                ints: 1024,
            },
            fat_entries: fat,
            difat_entries: difat,
            difat_sectors: vec![0; n],
            ..MsiBinary::<NoBssl>::default()
        }
    }

    /// An MSI image with the given FAT and DIFAT, for the FAT tests.
    fn msi_with_fat(fat: Vec<u32>, difat: Vec<u32>) -> MsiBinary<NoBssl> {
        MsiBinary::<NoBssl> {
            sector_format: new_sector_format(9).unwrap_or_default(),
            fat_entries: fat,
            difat_entries: difat,
            ..MsiBinary::<NoBssl>::default()
        }
    }

    #[test]
    fn packed_structures_have_the_sizes_of_the_format() {
        // The directory entry is 128 bytes, and the header content is 76 bytes.
        assert_eq!(NUM_DIR_ENTRY_BYTES, std::mem::size_of::<MsiDirEntry>());
        assert_eq!(NUM_HEADER_CONTENT_BYTES, std::mem::size_of::<MsiHeader>());
        assert_eq!(
            NUM_DIR_ENTRY_BYTES,
            encode_dir_entry(&MsiDirEntry::default()).len()
        );
        assert_eq!(
            NUM_HEADER_CONTENT_BYTES,
            encode_header(&MsiHeader::default()).len()
        );
    }

    #[test]
    fn constants_match_the_header() {
        assert_eq!(
            &[0x2b, 0x06, 0x01, 0x04, 0x01, 0xd6, 0x79, 0x02, 0x01, 0xce, 0x0f],
            &TAG_OID
        );
        assert_eq!(0x200, ATTRIBUTE_CERTIFICATE_REVISION);
        assert_eq!(2, ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA);
        assert_eq!(512, NUM_HEADER_TOTAL_BYTES);
        assert_eq!(109, NUM_DIFAT_HEADER_ENTRIES);
        assert_eq!(64, MINI_STREAM_SECTOR_SIZE);
        assert_eq!(4096, MINI_STREAM_CUTOFF_SIZE);
        assert_eq!(0xFFFF_FFFF, FAT_FREE_SECTOR);
        assert_eq!(0xFFFF_FFFE, FAT_END_OF_CHAIN);
        assert_eq!(0xFFFF_FFFD, FAT_FAT_SECTOR);
        assert_eq!(0xFFFF_FFFC, FAT_DIF_SECTOR);
        assert_eq!(0xFFFF_FFFB, FAT_RESERVED);
        assert_eq!(
            [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1],
            MSI_HEADER_SIGNATURE
        );
        assert_eq!([0u8; 16], MSI_HEADER_CLSID);
        // "\x05DigitalSignature" in UTF-16LE, then the terminating zero unit.
        assert_eq!(36, SIGNATURE_NAME.len());
        assert_eq!(&SIGNATURE_NAME[..2], &[0x05, 0x00]);
        assert_eq!(&SIGNATURE_NAME[32..], &[0x65, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn default_directory_entry_and_header_are_zero() {
        let entry = MsiDirEntry::default();
        let name = entry.name;
        let clsid = entry.clsid;
        let stream_size = entry.stream_size;
        let child = entry.child;
        assert!(name.iter().all(|&b| b == 0));
        assert!(clsid.iter().all(|&b| b == 0));
        assert_eq!((0, 0), (stream_size, child as u64));
        let header = MsiHeader::default();
        let header_magic = header.magic;
        let header_reserved = header.reserved;
        let first_difat_sector = header.first_difat_sector;
        assert!(header_magic.iter().all(|&b| b == 0));
        assert!(header_reserved.iter().all(|&b| b == 0));
        assert_eq!(0, first_difat_sector);
    }

    #[test]
    fn sector_format_depends_on_the_shift() {
        assert_eq!(
            Some(SectorFormat {
                size: 512,
                ints: 128
            }),
            new_sector_format(9)
        );
        assert_eq!(
            Some(SectorFormat {
                size: 4096,
                ints: 1024
            }),
            new_sector_format(12)
        );
        assert_eq!(None, new_sector_format(10));
        assert_eq!(None, new_sector_format(40));
    }

    #[test]
    fn last_in_sector_is_every_128th_entry_after_the_header() {
        let format = SectorFormat {
            size: 512,
            ints: 128,
        };
        assert!(!is_last_in_sector(&format, 0));
        assert!(!is_last_in_sector(&format, 108));
        assert!(!is_last_in_sector(&format, 109));
        assert!(is_last_in_sector(&format, 236));
        assert!(!is_last_in_sector(&format, 237));
        assert!(is_last_in_sector(&format, 364));
    }

    #[test]
    fn first_free_fat_entry_is_the_start_of_the_free_run() {
        assert_eq!(0, first_free_fat_entry_in(&[]));
        assert_eq!(3, first_free_fat_entry_in(&[1, 2, 3]));
        assert_eq!(
            2,
            first_free_fat_entry_in(&[1, 2, FAT_FREE_SECTOR, FAT_FREE_SECTOR])
        );
        assert_eq!(
            0,
            first_free_fat_entry_in(&[FAT_FREE_SECTOR, FAT_FREE_SECTOR])
        );
    }

    #[test]
    fn ensure_free_fat_entries_appends_a_fat_sector_when_needed() {
        let mut difat = vec![FAT_FREE_SECTOR; 109];
        difat[0] = 5;
        let mut msi = msi_with_fat(vec![1, 2, FAT_FREE_SECTOR], difat);
        // One free entry is there, but two are asked for: a FAT sector of 128
        // entries is appended, and its sector is listed in the DIFAT.
        let first = msi.ensure_free_fat_entries(2);
        assert_eq!(3, first);
        assert_eq!(3 + 128, msi.fat_entries.len());
        assert_eq!(FAT_FAT_SECTOR, msi.fat_entries[2]);
        assert_eq!(2, msi.difat_entries[1]);
        let num_fat_sectors = msi.header.num_fat_sectors;
        assert_eq!(1, num_fat_sectors);
    }

    #[test]
    fn read_chain_follows_the_fat_and_frees_it() {
        let mut fat = vec![1, FAT_END_OF_CHAIN];
        let mut contents: Vec<u8> = (0..16).collect();
        let stream = read_chain(&mut fat, &mut contents, 8, 0, 12, true);
        assert_eq!((0..12).collect::<Vec<u8>>(), stream);
        assert_eq!(FAT_FREE_SECTOR, fat[0]);
        assert_eq!(FAT_FREE_SECTOR, fat[1]);
        assert_eq!(0, contents[0]);
        assert_eq!(0, contents[11]);
        assert_eq!(12, contents[12]);
    }

    #[test]
    fn read_chain_fails_on_a_cycle_and_on_a_short_file() {
        let mut fat = vec![0];
        let mut contents = vec![0u8; 8];
        assert!(read_chain(&mut fat, &mut contents, 8, 0, 64, false).is_empty());
        let mut fat = vec![FAT_END_OF_CHAIN];
        assert!(read_chain(&mut fat, &mut contents, 8, 0, 9, false).is_empty());
    }

    #[test]
    fn get_msi_binary_for_test_counts_difat_sectors() {
        let msi = get_msi_binary_for_test(Vec::new(), vec![0; 109]);
        assert_eq!(0, msi.difat_sectors.len());
        let msi = get_msi_binary_for_test(Vec::new(), vec![0; 110]);
        let num_difat_sectors = msi.header.num_difat_sectors;
        assert_eq!(1, num_difat_sectors);
        assert_eq!(1, msi.difat_sectors.len());
        assert_eq!(new_sector_format(12), Some(msi.sector_format));
    }

    #[test]
    fn assign_difat_entry_fills_the_first_free_slot() {
        let mut difat = vec![FAT_FREE_SECTOR; 109];
        difat[0] = 7;
        let mut msi = msi_with_fat(Vec::new(), difat);
        msi.assign_difat_entry(42);
        assert_eq!(42, msi.difat_entries[1]);
        assert_eq!(7, msi.difat_entries[0]);
    }
}
