// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the unit tests of `chrome/updater/certificate_tag_unittest.cc` that
//! need no sample file, and of tests of the same code with synthetic input.
//! The tests that read `signed.exe.gz`, `GUH-untagged.msi` and the files of
//! `tagged_msi` are not ported: those files are not in the source tree.

use crate::certificate_tag::{create_msi_binary, create_pe_binary};
use crate::certificate_tag_asn1::{
    context_constructed, element, BIT_STRING, BOOLEAN, INTEGER, OBJECT, OCTET_STRING, SEQUENCE, SET,
};
use crate::certificate_tag_internal::{
    is_last_in_sector, new_sector_format, parse_tag_impl, set_tag_impl, MSIBinary, MSIHeader,
    ParseTagResult, FAT_DIF_SECTOR, FAT_END_OF_CHAIN, FAT_FAT_SECTOR, FAT_FREE_SECTOR,
    FAT_RESERVED, NUM_DIFAT_HEADER_ENTRIES, TAG_OID,
};

/// `GetFatEntries`: a FAT of `sectors` sectors, with `free_entries` free
/// entries at the end. One non-contiguous free entry is set before the end.
fn get_fat_entries(sectors: usize, free_entries: usize) -> Vec<u32> {
    // 1024 int32 entries per sector.
    let used_entries = 1024 * sectors - free_entries;
    let mut entries = vec![0u32; used_entries];
    if used_entries > 2 {
        entries[used_entries - 2] = FAT_FREE_SECTOR;
    }
    entries.resize(entries.len() + free_entries, FAT_FREE_SECTOR);
    entries
}

/// `GetDifatEntries`: a DIFAT with `sectors` sectors, and `free_entries` free
/// entries taken from the end. The header has 109 entries.
fn get_difat_entries(sectors: usize, free_entries: usize) -> Vec<u32> {
    // A sentinel sector number.
    const SENTINEL: u32 = 123;
    let mut entries = vec![0u32; NUM_DIFAT_HEADER_ENTRIES];
    for remaining in (1..=sectors).rev() {
        let mut block = vec![0u32; 1024];
        block[1023] = if remaining == 1 {
            FAT_END_OF_CHAIN
        } else {
            SENTINEL
        };
        entries.extend(block);
    }
    let mut i = entries.len() - 1;
    let mut free = free_entries;
    while free > 0 {
        if entries[i] != FAT_END_OF_CHAIN && entries[i] != SENTINEL {
            entries[i] = FAT_FREE_SECTOR;
            free -= 1;
        }
        i -= 1;
    }
    entries
}

/// `GetMsiBinary`: an MSI binary with version 4 and 4096-byte sectors.
fn get_msi_binary(fat_entries: &[u32], difat_entries: &[u32]) -> MSIBinary {
    // There are DIFAT sectors only if there are more than 109 entries.
    let n = if difat_entries.len() > NUM_DIFAT_HEADER_ENTRIES {
        (difat_entries.len() - NUM_DIFAT_HEADER_ENTRIES - 1) / 1024 + 1
    } else {
        0
    };
    MSIBinary {
        header: MSIHeader {
            dll_version: 4,
            sector_shift: 12,
            num_difat_sectors: n as u32,
            ..Default::default()
        },
        sector_format: new_sector_format(12).expect("4096-byte sectors"),
        fat_entries: fat_entries.to_vec(),
        difat_entries: difat_entries.to_vec(),
        difat_sectors: vec![0; n],
        ..Default::default()
    }
}

/// `VerifyAndRemoveDifatChaining`: checks the chaining entries of a DIFAT and
/// removes them.
fn verify_and_remove_difat_chaining(mut entries: Vec<u32>) -> Vec<u32> {
    let format = new_sector_format(12).expect("4096-byte sectors");
    for i in (0..entries.len()).rev() {
        if is_last_in_sector(&format, i as i64) {
            if i == entries.len() - 1 {
                assert_eq!(entries[i], FAT_END_OF_CHAIN);
            } else {
                assert!(entries[i] < FAT_RESERVED);
            }
            entries.remove(i);
        }
    }
    entries
}

/// `VerifyEntries`: checks that `new_entries` is `old_entries` with `added`
/// entries more, and that the changed entries are `changed_entries`.
fn verify_entries(
    added: usize,
    changed_entries: &[u32],
    old_entries: &[u32],
    new_entries: &[u32],
    is_difat: bool,
) {
    assert_eq!(new_entries.len() - old_entries.len(), added);

    // For a DIFAT, the chaining entries are removed first.
    let (old_entries, new_entries) = if is_difat {
        (
            verify_and_remove_difat_chaining(old_entries.to_vec()),
            verify_and_remove_difat_chaining(new_entries.to_vec()),
        )
    } else {
        (old_entries.to_vec(), new_entries.to_vec())
    };

    // The end of the old list may be past the end of the slice.
    let mut first_free = old_entries.len();
    while first_free > 0 && old_entries[first_free - 1] == FAT_FREE_SECTOR {
        first_free -= 1;
    }
    let same_entries = &new_entries[..first_free];
    let diff_entries = &new_entries[first_free..first_free + changed_entries.len()];
    let free_entries = &new_entries[first_free + changed_entries.len()..];
    assert_eq!(same_entries, &old_entries[..first_free]);
    assert_eq!(changed_entries, diff_entries);
    assert!(free_entries.iter().all(|&entry| entry == FAT_FREE_SECTOR));
}

#[test]
fn is_last_in_sector_test_cases() {
    // (index, sector shift, expected).
    let cases: &[(i64, u16, bool)] = &[
        (0, 12, false),
        (1, 12, false),
        (107, 12, false),
        (108, 12, false),
        (109, 12, false),
        (1131, 12, false),
        (1132, 12, true),
        (1133, 12, false),
        (2156, 12, true),
        (0, 9, false),
        (1, 9, false),
        (107, 9, false),
        (108, 9, false),
        (109, 9, false),
        (236, 9, true),
        (364, 9, true),
    ];
    for &(index, sector_shift, expected) in cases {
        let format = new_sector_format(sector_shift).expect("sector shift");
        assert_eq!(
            is_last_in_sector(&format, index),
            expected,
            "index {index}, sector shift {sector_shift}"
        );
    }
}

#[test]
fn msi_first_free_fat_entry_test_cases() {
    // (index of the used entry, expected first free entry).
    let cases: &[(usize, u64)] = &[(1023, 1024), (1000, 1001), (10, 11), (0, 1)];
    for &(index, expected) in cases {
        let mut entries = vec![FAT_FREE_SECTOR; 1024];
        entries[index] = 1;
        assert_eq!(MSIBinary::first_free_fat_entry(&entries), expected);
    }
}

/// One case of `CertificateTagMsiEnsureFreeDifatEntryTest`.
struct EnsureFreeDifatCase {
    difat_sectors: usize,
    num_free_difat_entries: usize,
    expected_changed_difat_entries: &'static [u32],
    expected_num_difat_entries_added: usize,
    num_fat_sectors: usize,
    num_free_fat_entries: usize,
    expected_changed_fat_entries: &'static [u32],
    expected_num_fat_entries_added: usize,
}

#[test]
fn msi_ensure_free_difat_entry_test_cases() {
    let cases = [
        // Free difat entry in header, no change.
        EnsureFreeDifatCase {
            difat_sectors: 0,
            num_free_difat_entries: 108,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 40,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        // No free difat entry, add a difat sector (1024 entries).
        EnsureFreeDifatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 40,
            expected_changed_fat_entries: &[FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 0,
        },
        // Free difat entry in sector, no change.
        EnsureFreeDifatCase {
            difat_sectors: 1,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 40,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        // No free difat entry, add a difat sector.
        EnsureFreeDifatCase {
            difat_sectors: 1,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 40,
            expected_changed_fat_entries: &[FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 0,
        },
        // Additional sector is completely empty, no change.
        EnsureFreeDifatCase {
            difat_sectors: 1,
            num_free_difat_entries: 1023,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 40,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        // Free difat entry; no free fat entry. No change to either.
        EnsureFreeDifatCase {
            difat_sectors: 0,
            num_free_difat_entries: 10,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 0,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        // No free difat entry; add a difat sector. No free fat entry; add a
        // fat sector.
        EnsureFreeDifatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1024],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 0,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeDifatCase {
            difat_sectors: 1,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1024],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 0,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
    ];
    for case in cases {
        let fat_entries = get_fat_entries(case.num_fat_sectors, case.num_free_fat_entries);
        let difat_entries = get_difat_entries(case.difat_sectors, case.num_free_difat_entries);
        let mut bin = get_msi_binary(&fat_entries, &difat_entries);
        assert!(bin.ensure_free_difat_entry().is_some());

        verify_entries(
            case.expected_num_difat_entries_added,
            case.expected_changed_difat_entries,
            &difat_entries,
            &bin.difat_entries,
            true,
        );
        verify_entries(
            case.expected_num_fat_entries_added,
            case.expected_changed_fat_entries,
            &fat_entries,
            &bin.fat_entries,
            false,
        );
    }
}

/// One case of `CertificateTagMsiEnsureFreeFatEntriesTest`.
struct EnsureFreeFatCase {
    difat_sectors: usize,
    num_free_difat_entries: usize,
    expected_changed_difat_entries: &'static [u32],
    expected_num_difat_entries_added: usize,
    num_fat_sectors: usize,
    num_free_fat_entries: usize,
    num_fat_entries_requested: u64,
    expected_changed_fat_entries: &'static [u32],
    expected_num_fat_entries_added: usize,
}

#[test]
fn msi_ensure_free_fat_entries_test_cases() {
    let cases = [
        // Note: The number of difat used entries should imply the # of fat
        // sectors. But that inconsistency doesn't affect these tests.
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 2,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 2,
            expected_changed_fat_entries: &[],
            expected_num_fat_entries_added: 0,
        },
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[1022],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1022],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[1024],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 0,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1024],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 0,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 1,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[1022],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 1,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1022],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 2,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[2046],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 2,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        EnsureFreeFatCase {
            difat_sectors: 2,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[2046],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 2,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 4,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        // These are unlikely cases, but they should work. Request exactly one
        // more sector free. The difat sector will consume a fat entry as well.
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 1,
            expected_changed_difat_entries: &[1022],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 1025,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 1024,
        },
        // Request more than one more sector.
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 2,
            expected_changed_difat_entries: &[1022, 1023],
            expected_num_difat_entries_added: 0,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 1026,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 2048,
        },
        // Request more than one sector because of additional difat sector.
        EnsureFreeFatCase {
            difat_sectors: 0,
            num_free_difat_entries: 0,
            expected_changed_difat_entries: &[1022, 1024],
            expected_num_difat_entries_added: 1024,
            num_fat_sectors: 1,
            num_free_fat_entries: 2,
            num_fat_entries_requested: 1025,
            expected_changed_fat_entries: &[FAT_FAT_SECTOR, FAT_DIF_SECTOR, FAT_FAT_SECTOR],
            expected_num_fat_entries_added: 2048,
        },
    ];
    for case in cases {
        let fat_entries = get_fat_entries(case.num_fat_sectors, case.num_free_fat_entries);
        let difat_entries = get_difat_entries(case.difat_sectors, case.num_free_difat_entries);
        let mut bin = get_msi_binary(&fat_entries, &difat_entries);
        assert!(bin
            .ensure_free_fat_entries(case.num_fat_entries_requested)
            .is_some());

        verify_entries(
            case.expected_num_difat_entries_added,
            case.expected_changed_difat_entries,
            &difat_entries,
            &bin.difat_entries,
            true,
        );
        verify_entries(
            case.expected_num_fat_entries_added,
            case.expected_changed_fat_entries,
            &fat_entries,
            &bin.fat_entries,
            false,
        );
    }
}

#[test]
fn msi_assign_difat_entry_test_cases() {
    // (difat sectors, free difat entries, assigned index, assigned value,
    // fat sectors, free fat entries).
    let cases: &[(usize, usize, usize, u32, usize, usize)] = &[
        (0, 1, 108, 1000, 1, 23),
        (0, 0, 109, 1000, 1, 23),
        (1, 1, 1131, 1000, 1, 23),
        (1, 0, 1133, 1000, 1, 23),
    ];
    for &(difat_sectors, free_difat, index, value, fat_sectors, free_fat) in cases {
        let fat_entries = get_fat_entries(fat_sectors, free_fat);
        let difat_entries = get_difat_entries(difat_sectors, free_difat);
        let mut bin = get_msi_binary(&fat_entries, &difat_entries);
        assert!(bin.assign_difat_entry(u64::from(value)).is_some());

        assert!(bin.difat_entries.len() > index);
        assert_eq!(bin.difat_entries[index], value);
    }
}

/// A certificate without extensions, so it holds no tag.
fn plain_certificate() -> Vec<u8> {
    let empty = || element(SEQUENCE, &[]);
    let mut tbs = Vec::new();
    tbs.extend(element(context_constructed(0), &element(INTEGER, &[2])));
    tbs.extend(element(INTEGER, &[1]));
    for _ in 0..5 {
        // signature algorithm, issuer, validity, subject and spki.
        tbs.extend(empty());
    }
    let mut cert = element(SEQUENCE, &tbs);
    cert.extend(empty());
    cert.extend(element(BIT_STRING, &[0]));
    element(SEQUENCE, &cert)
}

/// A ContentInfo with a signedData PKCS#7 object that holds `certificates` and
/// no signerInfos.
fn synthetic_pkcs7(certificates: &[Vec<u8>]) -> Vec<u8> {
    // signedData, 1.2.840.113549.1.7.2, and data, 1.2.840.113549.1.7.1.
    const SIGNED_DATA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    const DATA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
    let certs = certificates.concat();
    let mut pkcs7 = element(INTEGER, &[1]);
    pkcs7.extend(element(SET, &[]));
    pkcs7.extend(element(SEQUENCE, &element(OBJECT, &DATA)));
    pkcs7.extend(element(context_constructed(0), &certs));
    // signerInfos.
    pkcs7.extend(element(SET, &[]));
    let mut content_info = element(OBJECT, &SIGNED_DATA);
    content_info.extend(element(context_constructed(0), &element(SEQUENCE, &pkcs7)));
    element(SEQUENCE, &content_info)
}

#[test]
fn set_tag_impl_replaces_and_appends_tags() {
    let signed = synthetic_pkcs7(&[plain_certificate()]);
    assert_eq!(parse_tag_impl(&signed), ParseTagResult::Failed);

    // The plain certificate is kept, and a tagged one is added after it.
    let tagged = set_tag_impl(&signed, &[1, 2, 3, 4, 5]).expect("set tag");
    assert_eq!(tagged.len() % 8, 0);
    assert_eq!(
        parse_tag_impl(&tagged),
        ParseTagResult::Tag(vec![1, 2, 3, 4, 5])
    );

    // The tagged certificate is replaced. A tag of the same size keeps the
    // size of the data.
    let again = set_tag_impl(&tagged, &[1, 2, 3, 4, 6]).expect("set tag again");
    assert_eq!(again.len(), tagged.len());
    assert_eq!(
        parse_tag_impl(&again),
        ParseTagResult::Tag(vec![1, 2, 3, 4, 6])
    );
}

#[test]
fn set_tag_impl_fails_without_certificates() {
    let signed = synthetic_pkcs7(&[]);
    assert_eq!(set_tag_impl(&signed, &[1, 2, 3]), None);
}

/// A certificate whose only extension has `extension_oid` and the value
/// `extension_value`. The certificate has no tag.
fn certificate_with_extension(extension_oid: &[u8], extension_value: &[u8]) -> Vec<u8> {
    let mut tbs = Vec::new();
    tbs.extend(element(context_constructed(0), &element(INTEGER, &[2])));
    tbs.extend(element(INTEGER, &[1]));
    for _ in 0..5 {
        tbs.extend(element(SEQUENCE, &[]));
    }
    let mut extension = element(OBJECT, extension_oid);
    extension.extend(element(BOOLEAN, &[0xff]));
    extension.extend(element(OCTET_STRING, extension_value));
    let extensions = element(SEQUENCE, &element(SEQUENCE, &extension));
    tbs.extend(element(context_constructed(3), &extensions));
    let mut cert = element(SEQUENCE, &tbs);
    cert.extend(element(SEQUENCE, &[]));
    cert.extend(element(BIT_STRING, &[0]));
    element(SEQUENCE, &cert)
}

/// An extension OID that is not the tag OID.
fn other_extension_oid() -> [u8; 11] {
    let mut oid = TAG_OID;
    oid[10] ^= 1;
    oid
}

#[test]
fn parse_tag_impl_reports_empty_when_no_tag_extension() {
    let signed = synthetic_pkcs7(&[certificate_with_extension(&other_extension_oid(), &[9, 9])]);
    assert_eq!(parse_tag_impl(&signed), ParseTagResult::Empty);
}

/// A PE file with a certificate table that holds `signed_data`, a ContentInfo.
fn synthetic_pe(signed_data: &[u8]) -> Vec<u8> {
    // The offset of the PE header, and the optional header of 240 bytes, which
    // is PE32+ with 16 data directories.
    const PE_OFFSET: usize = 0x40;
    const OPTIONAL_HEADER: usize = PE_OFFSET + 4 + 20;
    const CERT_TABLE_ADDRESS: u32 = 512;

    let mut file = vec![0u8; 512];
    file[0..2].copy_from_slice(b"MZ");
    file[0x3c..0x40].copy_from_slice(&(PE_OFFSET as u32).to_le_bytes());
    file[PE_OFFSET..PE_OFFSET + 4].copy_from_slice(b"PE\0\0");
    file[PE_OFFSET + 4..PE_OFFSET + 6].copy_from_slice(&0x8664u16.to_le_bytes());
    file[PE_OFFSET + 20..PE_OFFSET + 22].copy_from_slice(&240u16.to_le_bytes());
    // IMAGE_FILE_EXECUTABLE_IMAGE.
    file[PE_OFFSET + 22..PE_OFFSET + 24].copy_from_slice(&0x0002u16.to_le_bytes());
    file[OPTIONAL_HEADER..OPTIONAL_HEADER + 2].copy_from_slice(&0x20bu16.to_le_bytes());
    file[OPTIONAL_HEADER + 108..OPTIONAL_HEADER + 112].copy_from_slice(&16u32.to_le_bytes());

    // The certificate table is data directory 4, which is at the end of the
    // file.
    let win_certificate_len = 8 + signed_data.len();
    let directory = OPTIONAL_HEADER + 144;
    file[directory..directory + 4].copy_from_slice(&CERT_TABLE_ADDRESS.to_le_bytes());
    file[directory + 4..directory + 8].copy_from_slice(&(win_certificate_len as u32).to_le_bytes());

    // The WIN_CERTIFICATE structure: its length, revision 0x200 and type 2.
    file.extend_from_slice(&(win_certificate_len as u32).to_le_bytes());
    file.extend_from_slice(&0x200u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(signed_data);
    file
}

#[test]
fn pe_binary_tag_round_trip_on_synthetic_file() {
    let certificate = certificate_with_extension(&other_extension_oid(), &[9, 9]);
    let file = synthetic_pe(&synthetic_pkcs7(&[certificate]));
    let mut bin = create_pe_binary(&file).expect("parse");
    assert_eq!(bin.tag(), None);

    let tagged = bin.set_tag(&[1, 2, 3, 4, 5]).expect("set tag");
    let mut tagged_bin = create_pe_binary(&tagged).expect("parse tagged");
    assert_eq!(tagged_bin.tag(), Some(vec![1, 2, 3, 4, 5]));

    let again = tagged_bin.set_tag(&[1, 2, 3, 4, 6]).expect("set tag again");
    assert_eq!(again.len(), tagged.len());
    let again_bin = create_pe_binary(&again).expect("parse again");
    assert_eq!(again_bin.tag(), Some(vec![1, 2, 3, 4, 6]));
}

#[test]
fn pe_binary_rejects_bad_certificate_size() {
    let certificate = certificate_with_extension(&other_extension_oid(), &[9, 9]);
    let mut file = synthetic_pe(&synthetic_pkcs7(&[certificate]));
    // The WIN_CERTIFICATE length must match the table size.
    file[512] ^= 1;
    assert!(create_pe_binary(&file).is_none());
}

#[test]
fn msi_header_round_trip() {
    let header = MSIHeader {
        magic: [1; 8],
        sector_shift: 12,
        num_difat_sectors: 7,
        first_difat_sector: 9,
        ..Default::default()
    };
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), 76);
    assert_eq!(MSIHeader::from_bytes(&bytes), Some(header));
    let format = new_sector_format(9).expect("512-byte sectors");
    assert_eq!(format.ints, 128);
}

#[test]
fn msi_binary_rejects_short_or_foreign_files() {
    assert!(MSIBinary::parse(&[0u8; 100]).is_none());
    // A 600-byte file of zeros has no MSI signature.
    assert!(MSIBinary::parse(&[0u8; 600]).is_none());
    assert!(create_msi_binary(&[0u8; 600]).is_none());
}
