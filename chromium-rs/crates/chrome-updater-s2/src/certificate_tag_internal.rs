// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/certificate_tag.cc`, and of the declarations of
//! `chrome/updater/certificate_tag_internal.h` that it uses.
//!
//! [`PEBinary`] and [`MSIBinary`] embed a tag in the superfluous certificate of
//! a signed Windows binary. The ASN.1 is read and written with
//! [`crate::certificate_tag_asn1`], which replaces the BoringSSL `CBS` and
//! `CBB` calls.
//!
//! The binaries own a copy of their input. The C++ keeps pointers into the
//! buffer that the caller passed.
//!
//! Where the C++ reads past the end of a buffer, or loops over a chain of
//! sectors without end, the Rust version stops with a failure. A count or a
//! size that is read from the file is checked against the size of the file
//! before it decides how much memory is used or how long a loop runs.

use crate::certificate_tag::BinaryInterface;
use crate::certificate_tag_asn1::{
    context_constructed, context_primitive, element, Cbs, BIT_STRING, BOOLEAN, INTEGER, NULL,
    OBJECT, OCTET_STRING, SEQUENCE, SET, UTC_TIME, UTF8_STRING,
};

/// `kTagOID`: the DER form of the extension OID 1.3.6.1.4.1.11129.2.1.9999.
pub const TAG_OID: [u8; 11] = [
    0x2b, 0x06, 0x01, 0x04, 0x01, 0xd6, 0x79, 0x02, 0x01, 0xce, 0x0f,
];

/// `kAttributeCertificateRevision`. The MSDN page says 0x100, but in practice
/// the value is 0x200.
pub const ATTRIBUTE_CERTIFICATE_REVISION: u16 = 0x200;

/// `kAttributeCertificateTypePKCS7SignedData`.
pub const ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA: u16 = 2;

/// `kNumHeaderContentBytes`: the bytes of the MSI header that the header
/// struct takes.
pub const NUM_HEADER_CONTENT_BYTES: usize = 76;

/// `kNumHeaderTotalBytes`: the bytes of the MSI header that are read.
pub const NUM_HEADER_TOTAL_BYTES: usize = 512;

/// `kNumDifatHeaderEntries`: the DIFAT entries in the MSI header.
pub const NUM_DIFAT_HEADER_ENTRIES: usize = 109;

/// `kNumDirEntryBytes`: the size of a directory entry.
pub const NUM_DIR_ENTRY_BYTES: usize = 128;

/// `kMiniStreamSectorSize`.
pub const MINI_STREAM_SECTOR_SIZE: u64 = 64;

/// `kMiniStreamCutoffSize`: streams below this size are in the mini stream.
pub const MINI_STREAM_CUTOFF_SIZE: u64 = 4096;

/// `kFatFreeSector`: an unallocated sector.
pub const FAT_FREE_SECTOR: u32 = 0xFFFF_FFFF;

/// `kFatEndOfChain`: the end of a chain of sectors.
pub const FAT_END_OF_CHAIN: u32 = 0xFFFF_FFFE;

/// `kFatFatSector`: a sector of the FAT.
pub const FAT_FAT_SECTOR: u32 = 0xFFFF_FFFD;

/// `kFatDifSector`: a sector of the DIFAT.
pub const FAT_DIF_SECTOR: u32 = 0xFFFF_FFFC;

/// `kFatReserved`.
pub const FAT_RESERVED: u32 = 0xFFFF_FFFB;

/// `kMsiHeaderSignature`.
pub const MSI_HEADER_SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

/// `kMsiHeaderClsid`.
pub const MSI_HEADER_CLSID: [u8; 16] = [0; 16];

/// `kSignatureName`: UTF-16 for "\05DigitalSignature", with the terminating
/// zero.
pub const SIGNATURE_NAME: [u8; 36] = [
    0x05, 0x00, 0x44, 0x00, 0x69, 0x00, 0x67, 0x00, 0x69, 0x00, 0x74, 0x00, 0x61, 0x00, 0x6c, 0x00,
    0x53, 0x00, 0x69, 0x00, 0x67, 0x00, 0x6e, 0x00, 0x61, 0x00, 0x74, 0x00, 0x75, 0x00, 0x72, 0x00,
    0x65, 0x00, 0x00, 0x00,
];

/// The result of `ParseTagImpl`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseTagResult {
    /// A parse error occurred.
    Failed,
    /// No parse error occurred, but there is no tag extension.
    Empty,
    /// The tag extension was found, with this value.
    Tag(Vec<u8>),
}

/// `SectorFormat`: the parameters of a sector of an MSI file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectorFormat {
    /// The size of a sector in bytes: 512 for version 3, 4096 for version 4.
    pub size: usize,
    /// The number of `u32` entries in a sector.
    pub ints: usize,
}

/// `NewSectorFormat`: returns the format for a sector shift of 9 or 12.
pub fn new_sector_format(sector_shift: u16) -> Option<SectorFormat> {
    let sector_size = 1usize.checked_shl(u32::from(sector_shift))?;
    if sector_size != 4096 && sector_size != 512 {
        // Unexpected MSI sector shift.
        return None;
    }
    Some(SectorFormat {
        size: sector_size,
        ints: sector_size / 4,
    })
}

/// `IsLastInSector`: whether `index` is the last entry of a DIFAT sector. The
/// last entry is the pointer to the next DIFAT sector, or the end-of-chain
/// marker. This does not apply to the entries in the MSI header.
pub fn is_last_in_sector(format: &SectorFormat, index: i64) -> bool {
    let header_entries = NUM_DIFAT_HEADER_ENTRIES as i64;
    index > header_entries
        && (index - (header_entries - 1)).checked_rem(format.ints as i64) == Some(0)
}

/// Reads a little-endian `u32` at `offset`, or returns `None` if the bytes are
/// not there.
fn read_u32le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let chunk: [u8; 4] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(chunk))
}

/// Writes `bytes` into `buf` at `offset`, or returns `None` if they do not fit.
fn write_at(buf: &mut [u8], offset: usize, bytes: &[u8]) -> Option<()> {
    let end = offset.checked_add(bytes.len())?;
    buf.get_mut(offset..end)?.copy_from_slice(bytes);
    Some(())
}

/// `MSIHeader`: the header of an MSI file, the first 76 bytes of the header
/// sector. Its fields are little endian on disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MSIHeader {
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

impl MSIHeader {
    /// `sizeof(MSIHeader)`.
    pub const SIZE: usize = NUM_HEADER_CONTENT_BYTES;

    /// Reads the header from the first `SIZE` bytes of `bytes`.
    pub fn from_bytes(bytes: &[u8]) -> Option<MSIHeader> {
        let mut cursor = Cbs::new(bytes);
        Some(MSIHeader {
            magic: cursor.get_array()?,
            clsid: cursor.get_array()?,
            minor_version: cursor.get_u16le()?,
            dll_version: cursor.get_u16le()?,
            byte_order: cursor.get_u16le()?,
            sector_shift: cursor.get_u16le()?,
            mini_sector_shift: cursor.get_u16le()?,
            reserved: cursor.get_array()?,
            num_dir_sectors: cursor.get_u32le()?,
            num_fat_sectors: cursor.get_u32le()?,
            first_dir_sector: cursor.get_u32le()?,
            transaction_signature_number: cursor.get_u32le()?,
            mini_stream_cutoff_size: cursor.get_u32le()?,
            first_mini_fat_sector: cursor.get_u32le()?,
            num_mini_fat_sectors: cursor.get_u32le()?,
            first_difat_sector: cursor.get_u32le()?,
            num_difat_sectors: cursor.get_u32le()?,
        })
    }

    /// The header as it is written to the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::SIZE);
        out.extend_from_slice(&self.magic);
        out.extend_from_slice(&self.clsid);
        for value in [
            self.minor_version,
            self.dll_version,
            self.byte_order,
            self.sector_shift,
            self.mini_sector_shift,
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&self.reserved);
        for value in [
            self.num_dir_sectors,
            self.num_fat_sectors,
            self.first_dir_sector,
            self.transaction_signature_number,
            self.mini_stream_cutoff_size,
            self.first_mini_fat_sector,
            self.num_mini_fat_sectors,
            self.first_difat_sector,
            self.num_difat_sectors,
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out
    }
}

/// `MSIDirEntry`: a directory entry of an MSI file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MSIDirEntry {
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

impl Default for MSIDirEntry {
    fn default() -> Self {
        MSIDirEntry {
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

impl MSIDirEntry {
    /// Reads a directory entry from the first `NUM_DIR_ENTRY_BYTES` bytes of
    /// `bytes`.
    pub fn from_bytes(bytes: &[u8]) -> Option<MSIDirEntry> {
        let mut cursor = Cbs::new(bytes);
        Some(MSIDirEntry {
            name: cursor.get_array()?,
            num_name_bytes: cursor.get_u16le()?,
            object_type: cursor.get_u8()?,
            color_flag: cursor.get_u8()?,
            left: cursor.get_u32le()?,
            right: cursor.get_u32le()?,
            child: cursor.get_u32le()?,
            clsid: cursor.get_array()?,
            state_flags: cursor.get_u32le()?,
            create_time: u64::from_le_bytes(cursor.get_array()?),
            modify_time: u64::from_le_bytes(cursor.get_array()?),
            stream_first_sector: cursor.get_u32le()?,
            stream_size: u64::from_le_bytes(cursor.get_array()?),
        })
    }

    /// The entry as it is written to the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(NUM_DIR_ENTRY_BYTES);
        out.extend_from_slice(&self.name);
        out.extend_from_slice(&self.num_name_bytes.to_le_bytes());
        out.push(self.object_type);
        out.push(self.color_flag);
        out.extend_from_slice(&self.left.to_le_bytes());
        out.extend_from_slice(&self.right.to_le_bytes());
        out.extend_from_slice(&self.child.to_le_bytes());
        out.extend_from_slice(&self.clsid);
        out.extend_from_slice(&self.state_flags.to_le_bytes());
        out.extend_from_slice(&self.create_time.to_le_bytes());
        out.extend_from_slice(&self.modify_time.to_le_bytes());
        out.extend_from_slice(&self.stream_first_sector.to_le_bytes());
        out.extend_from_slice(&self.stream_size.to_le_bytes());
        out
    }
}

/// `SignedDataDir`: the directory entry of the signedData stream, if a sector
/// holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignedDataDir {
    pub sig_dir_entry: MSIDirEntry,
    pub offset: u64,
    pub found: bool,
}

/// `PEBinary`: a Windows PE binary. It reads and writes a tag outside of the
/// signed area.
#[derive(Clone, Debug, Default)]
pub struct PEBinary {
    /// `binary_`: the whole input binary.
    pub(crate) binary: Vec<u8>,
    /// `content_info_`: the `WIN_CERTIFICATE` contents, a ContentInfo.
    pub(crate) content_info: Vec<u8>,
    /// `tag_`: the embedded tag, if any.
    pub(crate) tag: Option<Vec<u8>>,
    /// `attr_cert_offset_`: where the `WIN_CERTIFICATE` structure is.
    pub(crate) attr_cert_offset: usize,
    /// `certs_size_offset_`: where the size of the certificate table is in the
    /// optional header.
    pub(crate) certs_size_offset: usize,
}

impl PEBinary {
    /// `PEBinary::Parse`.
    pub fn parse(binary: &[u8]) -> Option<PEBinary> {
        // The offset in the file of the offset of the PE header.
        const PE_HEADER_OFFSET_OFFSET: usize = 0x3c;
        // "PE\0\0".
        const PE_MAGIC: u32 = 0x4550;
        // Two of the COFF "characteristic" flags.
        const COFF_CHARACTERISTIC_EXECUTABLE_IMAGE: u16 = 2;
        const COFF_CHARACTERISTIC_DLL: u16 = 0x2000;
        const PE32_MAGIC: u16 = 0x10b;
        const PE32_PLUS_MAGIC: u16 = 0x20b;
        const CERTIFICATE_TABLE_INDEX: u32 = 4;
        const FILE_HEADER_SIZE: usize = 20;

        let mut offset_cursor = Cbs::new(binary);
        offset_cursor.skip(PE_HEADER_OFFSET_OFFSET)?;
        let pe_offset = offset_cursor.get_u32le()?;

        let mut header = Cbs::new(binary);
        header.skip(pe_offset as usize)?;
        if header.get_u32le()? != PE_MAGIC {
            return None;
        }
        // The rest of the IMAGE_FILE_HEADER before the size of the optional
        // header.
        header.skip(16)?;
        let size_of_optional_header = header.get_u16le()?;
        let characteristics = header.get_u16le()?;
        if characteristics & COFF_CHARACTERISTIC_EXECUTABLE_IMAGE == 0
            || characteristics & COFF_CHARACTERISTIC_DLL != 0
        {
            return None;
        }
        let mut optional_header = Cbs::new(header.get_bytes(size_of_optional_header as usize)?);
        let optional_header_magic = optional_header.get_u16le()?;

        let (address_size, extra_header_bytes) = match optional_header_magic {
            PE32_PLUS_MAGIC => (8usize, 0usize),
            // PE32 has one more field in the optional header.
            PE32_MAGIC => (4usize, 4usize),
            _ => return None,
        };

        // Skip the Windows-specific fields, up to the number of data
        // directory entries.
        let to_skip = 22 + extra_header_bytes + address_size + 40 + address_size * 4 + 4;
        optional_header.skip(to_skip)?;
        let num_directory_entries = optional_header.get_u32le()?;
        if num_directory_entries > 4096 || num_directory_entries <= CERTIFICATE_TABLE_INDEX {
            return None;
        }
        optional_header.skip(CERTIFICATE_TABLE_INDEX as usize * 8)?;
        let cert_entry_virtual_addr = optional_header.get_u32le()?;
        let cert_entry_size = optional_header.get_u32le()?;
        // The certificate table is the last part of the file.
        if u64::from(cert_entry_virtual_addr) + u64::from(cert_entry_size) != binary.len() as u64 {
            return None;
        }

        let mut certs_cursor = Cbs::new(binary);
        certs_cursor.skip(cert_entry_virtual_addr as usize)?;
        let certs_bytes = certs_cursor.get_bytes(cert_entry_size as usize)?;

        // The WIN_CERTIFICATE structure.
        let mut certs = Cbs::new(certs_bytes);
        let expected_certs_len = certs.len();
        let certs_len = certs.get_u32le()?;
        if certs_len as usize != expected_certs_len {
            return None;
        }
        if certs.get_u16le()? != ATTRIBUTE_CERTIFICATE_REVISION {
            return None;
        }
        if certs.get_u16le()? != ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA {
            return None;
        }
        let signed_data = Cbs::new(certs.get_asn1_element(SEQUENCE)?);

        // The offset of the size of the certificate table, in the optional
        // header's data directory entry 4. The subtraction is checked: a
        // count that is too large fails the parse.
        let certs_size_offset = (pe_offset as usize
            + 4
            + FILE_HEADER_SIZE
            + size_of_optional_header as usize)
            .checked_sub(8 * (num_directory_entries as usize - CERTIFICATE_TABLE_INDEX as usize))?
            .checked_add(4)?;

        // Check that the size is also at that offset.
        let mut check = Cbs::new(binary);
        check.skip(certs_size_offset)?;
        if check.get_u32le()? != cert_entry_size {
            return None;
        }

        let mut ret = PEBinary {
            binary: binary.to_vec(),
            content_info: signed_data.as_span().to_vec(),
            tag: None,
            attr_cert_offset: cert_entry_virtual_addr as usize,
            certs_size_offset,
        };
        if !ret.parse_tag() {
            return None;
        }
        Some(ret)
    }

    /// `PEBinary::ParseTag`: sets the tag. Returns false on a parse error.
    fn parse_tag(&mut self) -> bool {
        match parse_tag_impl(&self.content_info) {
            ParseTagResult::Failed => false,
            ParseTagResult::Empty => true,
            ParseTagResult::Tag(tag) => {
                self.tag = Some(tag);
                true
            }
        }
    }
}

impl BinaryInterface for PEBinary {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }

    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>> {
        let signed_data = set_tag_impl(&self.content_info, tag)?;

        // The header of the `WIN_CERTIFICATE` structure: its size, the
        // revision and the type.
        let certs_size = u32::try_from(signed_data.len().checked_add(8)?).ok()?;
        let mut win_certificate_header = [0u8; 8];
        write_at(&mut win_certificate_header, 0, &certs_size.to_le_bytes())?;
        write_at(
            &mut win_certificate_header,
            4,
            &ATTRIBUTE_CERTIFICATE_REVISION.to_le_bytes(),
        )?;
        write_at(
            &mut win_certificate_header,
            6,
            &ATTRIBUTE_CERTIFICATE_TYPE_PKCS7_SIGNED_DATA.to_le_bytes(),
        )?;

        // The file up to the certificate table, then the new certificate table.
        if self.attr_cert_offset > self.binary.len() {
            return None;
        }
        let total_size = self.attr_cert_offset.checked_add(certs_size as usize)?;
        let mut ret = Vec::with_capacity(total_size);
        ret.extend_from_slice(self.binary.get(..self.attr_cert_offset)?);
        ret.extend_from_slice(&win_certificate_header);
        ret.extend_from_slice(&signed_data);

        // Write the new size into the data directory entry.
        write_at(&mut ret, self.certs_size_offset, &certs_size.to_le_bytes())?;
        Some(ret)
    }
}

/// `MSIBinary`: a Windows MSI file. It reads and writes a tag outside of the
/// signed area.
#[derive(Clone, Debug, Default)]
pub struct MSIBinary {
    /// `header_bytes_`: the header sector, the first 512 bytes of the file.
    pub(crate) header_bytes: Vec<u8>,
    /// `header_`: the parsed MSI header.
    pub(crate) header: MSIHeader,
    /// `sector_format_`.
    pub(crate) sector_format: SectorFormat,
    /// `contents_`: the file, without the header sector.
    pub(crate) contents: Vec<u8>,
    /// `sig_dir_offset_`: the offset of the signedData directory entry in
    /// `contents_`.
    pub(crate) sig_dir_offset: u64,
    /// `sig_dir_entry_`: the signedData directory entry.
    pub(crate) sig_dir_entry: MSIDirEntry,
    /// `signed_data_bytes_`: the PKCS#7 SignedData in DER form.
    pub(crate) signed_data_bytes: Vec<u8>,
    /// `fat_entries_`: all the FAT entries, in one list.
    pub(crate) fat_entries: Vec<u32>,
    /// `difat_entries_`: all the DIFAT entries, in one list.
    pub(crate) difat_entries: Vec<u32>,
    /// `difat_sectors_`: the DIFAT sectors, if any.
    pub(crate) difat_sectors: Vec<u32>,
    /// `tag_`: the embedded tag, if any.
    pub(crate) tag: Option<Vec<u8>>,
}

impl MSIBinary {
    /// `MSIBinary::Parse`.
    pub fn parse(file_contents: &[u8]) -> Option<MSIBinary> {
        if file_contents.len() < NUM_HEADER_TOTAL_BYTES {
            // The file is too short to hold the header.
            return None;
        }
        let header_bytes = file_contents.get(..NUM_HEADER_TOTAL_BYTES)?.to_vec();
        let header = MSIHeader::from_bytes(&header_bytes)?;
        if header.magic != MSI_HEADER_SIGNATURE || header.clsid != MSI_HEADER_CLSID {
            // Not an MSI file.
            return None;
        }
        let sector_format = new_sector_format(header.sector_shift)?;
        if file_contents.len() < sector_format.size {
            // The file is too short to hold a full header sector.
            return None;
        }
        let contents = file_contents.get(sector_format.size..)?.to_vec();
        let mut msi = MSIBinary {
            header_bytes,
            header,
            sector_format,
            contents,
            ..Default::default()
        };

        // The DIFAT must be read before the FAT, and the directory before the
        // signedData stream.
        msi.populate_difat_entries()?;
        msi.populate_fat_entries()?;
        if !msi.populate_signature_dir_entry() {
            return None;
        }
        msi.populate_signed_data()?;
        if !msi.parse_tag() {
            return None;
        }
        Some(msi)
    }

    /// `MSIBinary::ReadStream`. Reads `stream_size` bytes of the stream that
    /// starts at sector `start`. With `free_data`, it zeroes the sectors it
    /// reads and marks them free in the FAT. Returns `None` on an error, such
    /// as a chain that ends early or a size that is larger than the file.
    fn read_stream(
        &mut self,
        start: u32,
        stream_size: u64,
        force_fat: bool,
        free_data: bool,
    ) -> Option<Vec<u8>> {
        let mut sector_size = self.sector_format.size as u64;
        let mut mini_fat_entries: Option<Vec<u32>> = None;
        let mut mini_contents: Option<Vec<u8>> = None;

        // Streams under the cutoff are in the mini stream.
        if !force_fat && stream_size < MINI_STREAM_CUTOFF_SIZE {
            // Load the mini FAT.
            let mini_fat_size =
                u64::from(self.header.num_mini_fat_sectors) * self.sector_format.size as u64;
            let mini_fat_bytes = self.read_stream(
                self.header.first_mini_fat_sector,
                mini_fat_size,
                true,
                false,
            )?;
            mini_fat_entries = Some(
                mini_fat_bytes
                    .chunks_exact(4)
                    .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                    .collect(),
            );

            // Load the mini stream, which is the stream of the root directory
            // entry, the first entry of the directory.
            let root_offset =
                (self.header.first_dir_sector as usize).checked_mul(self.sector_format.size)?;
            let root_bytes = self
                .contents
                .get(root_offset..)?
                .get(..NUM_DIR_ENTRY_BYTES)?;
            let root = MSIDirEntry::from_bytes(root_bytes)?;
            mini_contents =
                Some(self.read_stream(root.stream_first_sector, root.stream_size, true, false)?);
            sector_size = MINI_STREAM_SECTOR_SIZE;
        }

        let fat_entries: &mut Vec<u32> = match mini_fat_entries.as_mut() {
            Some(entries) => entries,
            None => &mut self.fat_entries,
        };
        let contents: &mut Vec<u8> = match mini_contents.as_mut() {
            Some(bytes) => bytes,
            None => &mut self.contents,
        };

        // A stream cannot be longer than the sectors that hold it, so a larger
        // size is an error. This keeps the loop and the memory bounded.
        if stream_size > contents.len() as u64 {
            return None;
        }

        let mut sector = start;
        let mut size = stream_size;
        let mut stream = Vec::new();
        while size > 0 {
            if sector == FAT_END_OF_CHAIN || sector == FAT_FREE_SECTOR {
                // Ran out of sectors while copying the stream.
                return None;
            }
            let n = size.min(sector_size);
            let offset = u64::from(sector) * sector_size;
            let end = offset.checked_add(n)?;
            let start_index = usize::try_from(offset).ok()?;
            let end_index = usize::try_from(end).ok()?;
            stream.extend_from_slice(contents.get(start_index..end_index)?);
            size -= n;

            // Zero the sectors, if requested. The new signedData is written
            // at the end of the file, which may be where the old stream is.
            if free_data {
                contents.get_mut(start_index..end_index)?.fill(0);
            }

            // Find the next sector, then free the FAT entry of this one.
            let old = sector;
            sector = *fat_entries.get(old as usize)?;
            if free_data {
                *fat_entries.get_mut(old as usize)? = FAT_FREE_SECTOR;
            }
        }
        Some(stream)
    }

    /// `MSIBinary::PopulateFatEntries`.
    fn populate_fat_entries(&mut self) -> Option<()> {
        let size = self.sector_format.size;
        let ints = self.sector_format.ints;
        let mut fat_entries = Vec::new();
        for (i, &sector) in self.difat_entries.iter().enumerate() {
            // The last entry of a DIFAT sector is a chaining entry.
            if sector == FAT_FREE_SECTOR
                || sector == FAT_END_OF_CHAIN
                || is_last_in_sector(&self.sector_format, i as i64)
            {
                continue;
            }
            let offset = (sector as usize).checked_mul(size)?;
            for j in 0..ints {
                fat_entries.push(read_u32le(&self.contents, offset.checked_add(j * 4)?)?);
            }
        }
        self.fat_entries = fat_entries;
        Some(())
    }

    /// `MSIBinary::PopulateDifatEntries`.
    fn populate_difat_entries(&mut self) -> Option<()> {
        let size = self.sector_format.size;
        let ints = self.sector_format.ints;
        // The first 109 entries are in the header.
        let mut difat_entries = Vec::with_capacity(NUM_DIFAT_HEADER_ENTRIES);
        for i in 0..NUM_DIFAT_HEADER_ENTRIES {
            difat_entries.push(read_u32le(
                &self.header_bytes,
                NUM_HEADER_CONTENT_BYTES + i * 4,
            )?);
        }

        // Each DIFAT sector is a sector of the file, and no sector is listed
        // twice, so there can be no more of them than sectors. A larger count
        // is an error.
        let max_sectors = self.contents.len().checked_div(size)?;
        if self.header.num_difat_sectors as usize > max_sectors {
            return None;
        }
        let mut difat_sectors = Vec::new();
        for i in 0..self.header.num_difat_sectors {
            let sector = if i == 0 {
                self.header.first_difat_sector
            } else {
                *difat_entries.last()?
            };
            difat_sectors.push(sector);
            let start = (sector as usize).checked_mul(size)?;
            for j in 0..ints {
                difat_entries.push(read_u32le(&self.contents, start.checked_add(j * 4)?)?);
            }
        }
        self.difat_entries = difat_entries;
        self.difat_sectors = difat_sectors;
        Some(())
    }

    /// `MSIBinary::SignedDataDirFromSector`: looks for the signedData entry in
    /// one directory sector.
    fn signed_data_dir_from_sector(&self, dir_sector: u64) -> SignedDataDir {
        let size = self.sector_format.size;
        let Ok(dir_sector) = usize::try_from(dir_sector) else {
            return SignedDataDir::default();
        };
        let Some(base) = dir_sector.checked_mul(size) else {
            return SignedDataDir::default();
        };
        for i in 0..size / NUM_DIR_ENTRY_BYTES {
            let Some(offset) = base.checked_add(i * NUM_DIR_ENTRY_BYTES) else {
                return SignedDataDir::default();
            };
            let Some(bytes) = self
                .contents
                .get(offset..)
                .and_then(|rest| rest.get(..NUM_DIR_ENTRY_BYTES))
            else {
                return SignedDataDir::default();
            };
            let Some(entry) = MSIDirEntry::from_bytes(bytes) else {
                return SignedDataDir::default();
            };
            // The name must match exactly, including its length.
            let name_len = usize::from(entry.num_name_bytes);
            if entry.name.get(..name_len) == Some(&SIGNATURE_NAME[..]) {
                return SignedDataDir {
                    sig_dir_entry: entry,
                    offset: offset as u64,
                    found: true,
                };
            }
        }
        SignedDataDir::default()
    }

    /// `MSIBinary::PopulateSignatureDirEntry`. Returns false if the entry is
    /// not found.
    fn populate_signature_dir_entry(&mut self) -> bool {
        let mut dir_sector = u64::from(self.header.first_dir_sector);
        // A chain of directory sectors cannot be longer than the sectors of the
        // file. A longer chain is a cycle.
        let max_steps = self
            .contents
            .len()
            .checked_div(self.sector_format.size)
            .unwrap_or(0);
        for _ in 0..=max_steps {
            let found = self.signed_data_dir_from_sector(dir_sector);
            if found.found {
                self.sig_dir_entry = found.sig_dir_entry;
                self.sig_dir_offset = found.offset;
                return true;
            }

            // Not in this sector: go to the next directory sector.
            let Some(&next) = usize::try_from(dir_sector)
                .ok()
                .and_then(|sector| self.fat_entries.get(sector))
            else {
                return false;
            };
            if next == FAT_END_OF_CHAIN {
                // The signature stream is not in the MSI file.
                return false;
            }
            dir_sector = u64::from(next);
        }
        false
    }

    /// `MSIBinary::PopulateSignedData`.
    fn populate_signed_data(&mut self) -> Option<()> {
        let stream_size = if self.header.dll_version != 3 {
            self.sig_dir_entry.stream_size
        } else {
            self.sig_dir_entry.stream_size & 0x7FFF_FFFF
        };
        let start = self.sig_dir_entry.stream_first_sector;
        self.signed_data_bytes = self.read_stream(start, stream_size, false, true)?;
        Some(())
    }

    /// `MSIBinary::AssignDifatEntry`: puts `fat_sector` at the end of the
    /// DIFAT list.
    pub(crate) fn assign_difat_entry(&mut self, fat_sector: u64) -> Option<()> {
        self.ensure_free_difat_entry()?;

        // Walk back over the free entries at the end of the list. An entry that
        // is the last of a DIFAT sector is skipped together with the free entry
        // before it.
        let mut i = self.difat_entries.len().checked_sub(1)?;
        loop {
            let prev = i.checked_sub(1)?;
            let prev_is_free = self.difat_entries.get(prev) == Some(&FAT_FREE_SECTOR);
            let prev_is_skipped_free = is_last_in_sector(&self.sector_format, prev as i64)
                && self.difat_entries.get(prev.checked_sub(1)?) == Some(&FAT_FREE_SECTOR);
            if !(prev_is_free || prev_is_skipped_free) {
                break;
            }
            i = prev;
        }
        *self.difat_entries.get_mut(i)? = u32::try_from(fat_sector).ok()?;
        Some(())
    }

    /// `MSIBinary::EnsureFreeDifatEntry`: makes sure that there is a free entry
    /// at the end of the DIFAT list, adding a DIFAT sector if needed.
    pub(crate) fn ensure_free_difat_entry(&mut self) -> Option<()> {
        // The list holds at least the 109 header entries.
        let mut i = self.difat_entries.len().checked_sub(1)?;
        if *self.difat_entries.get(i)? == FAT_END_OF_CHAIN {
            i = i.checked_sub(1)?;
        }
        if *self.difat_entries.get(i)? == FAT_FREE_SECTOR {
            return Some(());
        }
        let old_difat_tail = self.difat_entries.len() - 1;

        // Allocate another sector of DIFAT entries.
        let new_len = self
            .difat_entries
            .len()
            .checked_add(self.sector_format.ints)?;
        self.difat_entries.resize(new_len, FAT_FREE_SECTOR);
        *self.difat_entries.last_mut()? = FAT_END_OF_CHAIN;

        // Mark the new DIFAT sector in the FAT.
        let sector = self.ensure_free_fat_entries(1)?;
        let sector_u32 = u32::try_from(sector).ok()?;
        *self.fat_entries.get_mut(usize::try_from(sector).ok()?)? = FAT_DIF_SECTOR;

        // The pointer to the new sector goes in the header, or in the previous
        // DIFAT sector.
        if self.header.num_difat_sectors == 0 {
            self.header.first_difat_sector = sector_u32;
        } else {
            *self.difat_entries.get_mut(old_difat_tail)? = sector_u32;
        }
        self.header.num_difat_sectors = self.header.num_difat_sectors.checked_add(1)?;

        self.difat_sectors.push(sector_u32);
        Some(())
    }

    /// `MSIBinary::FirstFreeFatEntry(const std::vector<uint32_t>&)`: the index
    /// of the first free entry at the end of `entries`. It is the length of
    /// `entries` if there are no free entries at the end.
    pub fn first_free_fat_entry(entries: &[u32]) -> u64 {
        let mut first_free_index = entries.len();
        while first_free_index > 0 && entries.get(first_free_index - 1) == Some(&FAT_FREE_SECTOR) {
            first_free_index -= 1;
        }
        first_free_index as u64
    }

    /// `MSIBinary::FirstFreeFatEntry()`: the first free entry at the end of the
    /// FAT.
    fn first_free_fat(&self) -> u64 {
        Self::first_free_fat_entry(&self.fat_entries)
    }

    /// `MSIBinary::EnsureFreeFatEntries`: makes sure there are at least `n`
    /// free entries at the end of the FAT. Returns the first of them.
    pub(crate) fn ensure_free_fat_entries(&mut self, n: u64) -> Option<u64> {
        loop {
            let size_fat = self.fat_entries.len() as u64;
            let first_free_index = self.first_free_fat();
            if size_fat.checked_sub(first_free_index)? >= n {
                // There are already enough free sectors.
                return Some(first_free_index);
            }

            // Append another FAT sector. The order of these calls matters:
            // `assign_difat_entry` may move `first_free_index`. A sector with no
            // entries cannot make room, so that case is an error.
            if self.sector_format.ints == 0 {
                return None;
            }
            let new_len = self
                .fat_entries
                .len()
                .checked_add(self.sector_format.ints)?;
            self.fat_entries.resize(new_len, FAT_FREE_SECTOR);
            let first_free_usize = usize::try_from(first_free_index).ok()?;
            *self.fat_entries.get_mut(first_free_usize)? = FAT_FAT_SECTOR;
            self.assign_difat_entry(first_free_index)?;

            self.header.num_fat_sectors = self.header.num_fat_sectors.checked_add(1)?;
        }
    }

    /// `MSIBinary::BuildBinary`: returns a file with `signed_data` as the
    /// signedData stream. Returns `Some(empty)` if `signed_data` is shorter
    /// than a 4096-byte sector, as the C++ does. Returns `None` where the C++
    /// stops with a CHECK.
    fn build_binary(&mut self, signed_data: &[u8]) -> Option<Vec<u8>> {
        if (signed_data.len() as u64) < MINI_STREAM_CUTOFF_SIZE {
            // Writing SignedData of less than 4096 bytes is not supported.
            return Some(Vec::new());
        }
        let size = self.sector_format.size;
        let ints = self.sector_format.ints;

        // Ensure there are enough free FAT entries for the signedData.
        let num_signed_data_sectors = (signed_data.len() as u64 - 1) / size as u64 + 1;
        let first_signed_data_sector = self.ensure_free_fat_entries(num_signed_data_sectors)?;

        // Chain the sectors of the signedData, in a copy of the FAT.
        let mut new_fat_entries = self.fat_entries.clone();
        for i in 0..num_signed_data_sectors - 1 {
            let index = usize::try_from(first_signed_data_sector + i).ok()?;
            *new_fat_entries.get_mut(index)? = (first_signed_data_sector + i + 1) as u32;
        }
        let last_index =
            usize::try_from(first_signed_data_sector + num_signed_data_sectors - 1).ok()?;
        *new_fat_entries.get_mut(last_index)? = FAT_END_OF_CHAIN;

        // The directory entry of the signedData, in a copy.
        let mut new_sig_dir_entry = self.sig_dir_entry;
        new_sig_dir_entry.stream_first_sector = first_signed_data_sector as u32;
        new_sig_dir_entry.stream_size = signed_data.len() as u64;
        let signed_data_offset = usize::try_from(first_signed_data_sector)
            .ok()?
            .checked_mul(size)?;

        let new_contents_size = usize::try_from(
            (size as u64).checked_mul(Self::first_free_fat_entry(&new_fat_entries))?,
        )
        .ok()?;
        let binary_len = size.checked_add(new_contents_size)?;
        let mut binary = vec![0u8; binary_len];

        // The header sector: the header, then the first 109 DIFAT entries.
        write_at(&mut binary, 0, &self.header.to_bytes())?;
        let difat_header: Vec<u8> = self
            .difat_entries
            .get(..NUM_DIFAT_HEADER_ENTRIES)?
            .iter()
            .flat_map(|entry| entry.to_le_bytes())
            .collect();
        write_at(&mut binary, NUM_HEADER_CONTENT_BYTES, &difat_header)?;

        // The contents are written after the header sector. A failed CHECK in
        // the C++ is None here.
        if new_contents_size <= signed_data_offset.checked_add(signed_data.len())? {
            return None;
        }
        // The file up to the signedData stream, from the old contents.
        write_at(&mut binary, size, self.contents.get(..signed_data_offset)?)?;
        // The directory entry of the signedData stream.
        let sig_dir_offset = usize::try_from(self.sig_dir_offset).ok()?;
        write_at(
            &mut binary,
            size.checked_add(sig_dir_offset)?,
            &new_sig_dir_entry.to_bytes(),
        )?;
        // The DIFAT sectors, in case they were added for a large file.
        for (i, &sector) in self.difat_sectors.iter().enumerate() {
            let index = NUM_DIFAT_HEADER_ENTRIES + i * ints;
            let offset = (sector as usize).checked_mul(size)?;
            for j in 0..ints {
                let value = *self.difat_entries.get(index + j)?;
                write_at(
                    &mut binary,
                    size.checked_add(offset + j * 4)?,
                    &value.to_le_bytes(),
                )?;
            }
        }
        // The FAT sectors, from the modified copy.
        let mut index = 0usize;
        for (i, &sector) in self.difat_entries.iter().enumerate() {
            if sector != FAT_FREE_SECTOR
                && sector != FAT_END_OF_CHAIN
                && !is_last_in_sector(&self.sector_format, i as i64)
            {
                let offset = (sector as usize).checked_mul(size)?;
                for j in 0..ints {
                    let value = *new_fat_entries.get(index + j)?;
                    write_at(
                        &mut binary,
                        size.checked_add(offset + j * 4)?,
                        &value.to_le_bytes(),
                    )?;
                }
                index += ints;
            }
        }
        // The signedData. The sectors allocated for it are contiguous, and the
        // rest of the new contents is zero.
        write_at(
            &mut binary,
            size.checked_add(signed_data_offset)?,
            signed_data,
        )?;
        Some(binary)
    }

    /// `MSIBinary::ParseTag`: sets the tag from the signedData. Returns false
    /// on a parse error.
    fn parse_tag(&mut self) -> bool {
        match parse_tag_impl(&self.signed_data_bytes) {
            ParseTagResult::Failed => false,
            ParseTagResult::Empty => true,
            ParseTagResult::Tag(tag) => {
                self.tag = Some(tag);
                true
            }
        }
    }
}

impl BinaryInterface for MSIBinary {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }

    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>> {
        let signed_data = set_tag_impl(&self.signed_data_bytes, tag)?;
        self.build_binary(&signed_data)
    }
}

/// `CreatePEBinary`: parses a PE binary.
pub fn create_pe_binary(contents: &[u8]) -> Option<Box<dyn BinaryInterface>> {
    PEBinary::parse(contents).map(|binary| Box::new(binary) as Box<dyn BinaryInterface>)
}

/// `CreateMSIBinary`: parses an MSI binary.
pub fn create_msi_binary(contents: &[u8]) -> Option<Box<dyn BinaryInterface>> {
    MSIBinary::parse(contents).map(|binary| Box::new(binary) as Box<dyn BinaryInterface>)
}

/// `ParseTagImpl`: parses the `signed_data` PKCS#7 object. It looks at the
/// last certificate in the list, and at the extensions of that certificate.
pub fn parse_tag_impl(signed_data: &[u8]) -> ParseTagResult {
    find_tag(signed_data).unwrap_or(ParseTagResult::Failed)
}

/// The body of [`parse_tag_impl`]. `None` is a parse error.
fn find_tag(signed_data: &[u8]) -> Option<ParseTagResult> {
    // See https://tools.ietf.org/html/rfc2315#section-7
    let mut content_info = Cbs::new(signed_data);
    let content_info_body = content_info.get_asn1(SEQUENCE)?;
    let mut content_info = Cbs::new(content_info_body);
    // The type.
    content_info.get_asn1(OBJECT)?;
    let pkcs7_wrapper = content_info.get_asn1(context_constructed(0))?;

    // See https://tools.ietf.org/html/rfc2315#section-9.1
    let pkcs7_body = Cbs::new(pkcs7_wrapper).get_asn1(SEQUENCE)?;
    let mut pkcs7 = Cbs::new(pkcs7_body);
    // The version, the digests and the contentInfo.
    pkcs7.get_asn1(INTEGER)?;
    pkcs7.get_asn1(SET)?;
    pkcs7.get_asn1(SEQUENCE)?;
    let certs = pkcs7.get_asn1(context_constructed(0))?;

    let mut certs = Cbs::new(certs);
    let mut last_cert: Option<&[u8]> = None;
    while !certs.is_empty() {
        last_cert = Some(certs.get_asn1(SEQUENCE)?);
    }
    let last_cert = last_cert?;

    // See https://tools.ietf.org/html/rfc5280#section-4.1 for the X.509
    // structure.
    let tbs_cert = Cbs::new(last_cert).get_asn1(SEQUENCE)?;
    let mut tbs_cert = Cbs::new(tbs_cert);
    // The version.
    tbs_cert.get_optional_asn1(context_constructed(0))?;
    // The serial number, the signature algorithm, the issuer, the validity,
    // the subject and the subjectPublicKeyInfo.
    tbs_cert.get_asn1(INTEGER)?;
    tbs_cert.get_asn1(SEQUENCE)?;
    tbs_cert.get_asn1(SEQUENCE)?;
    tbs_cert.get_asn1(SEQUENCE)?;
    tbs_cert.get_asn1(SEQUENCE)?;
    tbs_cert.get_asn1(SEQUENCE)?;
    // The unique IDs.
    tbs_cert.get_optional_asn1(context_primitive(1))?;
    tbs_cert.get_optional_asn1(context_primitive(2))?;
    // The extensions are required here. Without them the result is a failure.
    let outer_extensions = tbs_cert.get_optional_asn1(context_constructed(3))??;

    let mut outer = Cbs::new(outer_extensions);
    let extensions = outer.get_asn1(SEQUENCE)?;
    let mut extensions = Cbs::new(extensions);
    while !extensions.is_empty() {
        let extension = extensions.get_asn1(SEQUENCE)?;
        let mut extension = Cbs::new(extension);
        let oid = extension.get_asn1(OBJECT)?;
        // The critical flag is optional.
        if extension.peek_asn1_tag(BOOLEAN) {
            extension.get_asn1(BOOLEAN)?;
        }
        let contents = Cbs::new(extension.get_asn1(OCTET_STRING)?);
        if !extension.is_empty() {
            return None;
        }
        if oid == TAG_OID {
            return Some(ParseTagResult::Tag(contents.as_span().to_vec()));
        }
    }
    Some(ParseTagResult::Empty)
}

/// Copies the next element of `input`, whatever its tag, to `out`.
fn copy_asn1(out: &mut Vec<u8>, input: &mut Cbs) -> Option<()> {
    let (_, whole, _) = input.get_any_asn1_element()?;
    out.extend_from_slice(whole);
    Some(())
}

/// `AddName`: returns a Name with a single commonName.
fn add_name(common_name: &str) -> Vec<u8> {
    // The DER form of the OID 2.5.4.3, commonName.
    const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];
    let mut attribute = element(OBJECT, &COMMON_NAME);
    attribute.extend(element(UTF8_STRING, common_name.as_bytes()));
    element(SEQUENCE, &element(SET, &element(SEQUENCE, &attribute)))
}

/// The mock certificate of `SetTagImpl`: a self-signed certificate whose one
/// extension holds `tag`. The signature is a dummy.
fn mock_certificate(tag: &[u8]) -> Vec<u8> {
    // DER-encoded OIDs.
    const SHA256_WITH_RSA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    const EC_PUBLIC_KEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const P256: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const SHA256_RSA_ENCRYPTION: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    // An X9.62 uncompressed P-256 point, where x = 0.
    const PUBLIC_KEY_POINT: [u8; 65] = [
        0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
        0x66, 0x48, 0x5c, 0x78, 0x0e, 0x2f, 0x83, 0xd7, 0x24, 0x33, 0xbd, //
        0x5d, 0x84, 0xa0, 0x6b, 0xb6, 0x54, 0x1c, 0x2a, 0xf3, 0x1d, 0xae, //
        0x87, 0x17, 0x28, 0xbf, 0x85, 0x6a, 0x17, 0x4f, 0x93, 0xf4,
    ];

    // An AlgorithmIdentifier with a NULL parameter.
    let algorithm_identifier = |oid: &[u8]| {
        let mut contents = element(OBJECT, oid);
        contents.extend(element(NULL, &[]));
        element(SEQUENCE, &contents)
    };

    // The TBSCertificate. Version 3 is written as 2, as X.509 counts from 0.
    let mut tbs = Vec::new();
    tbs.extend(element(context_constructed(0), &element(INTEGER, &[2])));
    tbs.extend(element(INTEGER, &[1]));
    tbs.extend(algorithm_identifier(&SHA256_WITH_RSA));
    tbs.extend(add_name("Dummy issuer"));
    let mut validity = element(UTC_TIME, b"130101100000Z");
    validity.extend(element(UTC_TIME, b"130401100000Z"));
    tbs.extend(element(SEQUENCE, &validity));
    tbs.extend(add_name("Dummy certificate"));
    let mut key_params = element(OBJECT, &EC_PUBLIC_KEY);
    key_params.extend(element(OBJECT, &P256));
    let mut spki = element(SEQUENCE, &key_params);
    // The zero is the count of unused bits.
    let mut public_key = vec![0u8];
    public_key.extend_from_slice(&PUBLIC_KEY_POINT);
    spki.extend(element(BIT_STRING, &public_key));
    tbs.extend(element(SEQUENCE, &spki));
    // The extension that holds the tag, marked not critical.
    let mut extension = element(OBJECT, &TAG_OID);
    extension.extend(element(BOOLEAN, &[0]));
    extension.extend(element(OCTET_STRING, tag));
    let extensions = element(SEQUENCE, &element(SEQUENCE, &extension));
    tbs.extend(element(context_constructed(3), &extensions));

    // The certificate: the TBSCertificate, the signature algorithm, and a
    // dummy signature of two zero bytes.
    let mut cert = element(SEQUENCE, &tbs);
    cert.extend(algorithm_identifier(&SHA256_RSA_ENCRYPTION));
    cert.extend(element(BIT_STRING, &[0, 0]));
    element(SEQUENCE, &cert)
}

/// `SetTagImpl`: returns `signed_data` with `tag` in its last certificate. A
/// certificate with a tag is replaced, and another one is added after the
/// certificates without a tag. Returns `None` on an error.
pub fn set_tag_impl(signed_data: &[u8], tag: &[u8]) -> Option<Vec<u8>> {
    // Copy the ContentInfo up to the list of certificates.
    let mut content_info = Cbs::new(signed_data);
    let content_info_body = content_info.get_asn1(SEQUENCE)?;
    let mut content_info = Cbs::new(content_info_body);
    let mut content_info_out = Vec::new();
    copy_asn1(&mut content_info_out, &mut content_info)?;
    let pkcs7_wrapper = content_info.get_asn1(context_constructed(0))?;

    let pkcs7_body = Cbs::new(pkcs7_wrapper).get_asn1(SEQUENCE)?;
    let mut pkcs7 = Cbs::new(pkcs7_body);
    let mut pkcs7_out = Vec::new();
    copy_asn1(&mut pkcs7_out, &mut pkcs7)?;
    copy_asn1(&mut pkcs7_out, &mut pkcs7)?;
    copy_asn1(&mut pkcs7_out, &mut pkcs7)?;
    let certs = pkcs7.get_asn1(context_constructed(0))?;

    // Copy the certificates, but hold back the last one.
    let mut certs = Cbs::new(certs);
    let mut certs_out = Vec::new();
    let mut have_last_cert = false;
    let mut last_cert: &[u8] = &[];
    while !certs.is_empty() {
        if have_last_cert {
            certs_out.extend_from_slice(last_cert);
        }
        last_cert = certs.get_asn1_element(SEQUENCE)?;
        have_last_cert = true;
    }
    if !have_last_cert {
        return None;
    }

    // Keep the last certificate, unless it holds a tag. That one is replaced.
    if !matches!(parse_tag_impl(signed_data), ParseTagResult::Tag(_)) {
        certs_out.extend_from_slice(last_cert);
    }
    certs_out.extend(mock_certificate(tag));

    pkcs7_out.extend(element(context_constructed(0), &certs_out));
    // The signerInfos. Nothing may be left after them.
    copy_asn1(&mut pkcs7_out, &mut pkcs7)?;
    if !pkcs7.is_empty() {
        return None;
    }

    content_info_out.extend(element(
        context_constructed(0),
        &element(SEQUENCE, &pkcs7_out),
    ));
    let mut ret = element(SEQUENCE, &content_info_out);
    // Pad to a multiple of eight bytes.
    let padding = (8 - ret.len() % 8) % 8;
    ret.resize(ret.len() + padding, 0);
    Some(ret)
}
