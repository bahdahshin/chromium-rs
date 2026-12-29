// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/pkg_tag.{h,cc}`.
//!
//! Reads and writes the updater tag of a macOS `.pkg` file. A `.pkg` is a XAR
//! archive, and the tag is stored after the archive's payload, before the
//! notarization trailer. The C++ parses the XAR table of contents with the
//! XML DOM and zlib. Here those are traits, which the caller supplies.

use std::rc::Rc;

use chrome_updater_6::tag::{get_tag_from_tag_string, read_tag_and_offset, ReadTagResult};
use chromium_base::bytes::Reader;
use chromium_base::strings::trim_ascii_whitespace;
use services_data_decoder_s1::xml_dom::{Document, Node, NodeType, XmlDecoder};

/// `updater::tagging::PkgTagError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkgTagError {
    BufferTooSmall,
    InvalidXarMagic,
    InvalidXarHeader,
    InvalidTocSize,
    TocDecompressionFailed,
    InvalidTocXml,
    InvalidDescriptorNode,
    IntegerOverflow,
    PayloadOutOfBounds,
    InvalidTrailer,
}

/// `operator<<(std::ostream&, PkgTagError)`: the name of the error. The LOG
/// calls that use it are not ported.
pub fn pkg_tag_error_name(error: PkgTagError) -> &'static str {
    match error {
        PkgTagError::BufferTooSmall => "kBufferTooSmall",
        PkgTagError::InvalidXarMagic => "kInvalidXarMagic",
        PkgTagError::InvalidXarHeader => "kInvalidXarHeader",
        PkgTagError::InvalidTocSize => "kInvalidTocSize",
        PkgTagError::TocDecompressionFailed => "kTocDecompressionFailed",
        PkgTagError::InvalidTocXml => "kInvalidTocXml",
        PkgTagError::InvalidDescriptorNode => "kInvalidDescriptorNode",
        PkgTagError::IntegerOverflow => "kIntegerOverflow",
        PkgTagError::PayloadOutOfBounds => "kPayloadOutOfBounds",
        PkgTagError::InvalidTrailer => "kInvalidTrailer",
    }
}

/// `updater::tagging::BinaryInterface` (chrome/updater/certificate_tag.h). That
/// header is not ported in this crate, so the interface is declared here with
/// the two methods that this file implements.
pub trait BinaryInterface {
    /// The tag that the binary carries, if it has one.
    fn tag(&self) -> Option<Vec<u8>>;

    /// Returns the contents of the binary with `tag` in place of the old tag.
    /// Returns `None` if the new size overflows. Like the C++ `SetTag`, this
    /// method is not `const`, so it takes `&mut self`.
    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>>;
}

/// The zlib `uncompress` call of `third_party/zlib/zlib.h`. It is not in the
/// crates, so the caller supplies it.
pub trait ZlibUncompress {
    /// `uncompress(dest, &dest_len, source, source_len)`. Returns the output,
    /// which has at most `dest_len` bytes, or `None` if zlib does not return
    /// `Z_OK`. An implementation must never return more than `dest_len`.
    fn uncompress(&self, source: &[u8], dest_len: usize) -> Option<Vec<u8>>;
}

/// Format defined in <https://en.wikipedia.org/wiki/Xar_(archiver)>.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct XarHeader {
    size: u16,
    version: u16,
    toc_length_compressed: u64,
    toc_length_uncompressed: u64,
    cksum_alg: u32,
}

const XAR_HEADER_MAGIC: [u8; 4] = *b"xar!";
const XAR_HEADER_MAGIC_SIZE: usize = XAR_HEADER_MAGIC.len();
const XAR_HEADER_ON_DISK_SIZE: usize = 24;
const MIN_XAR_HEADER_SIZE: usize = XAR_HEADER_ON_DISK_SIZE + XAR_HEADER_MAGIC_SIZE;

const PACKAGE_TRAILER_SIZE: usize = 16;
const PACKAGE_TRAILER_MAGIC: [u8; 4] = *b"t8lr";
const PACKAGE_TRAILER_MAGIC_SIZE: usize = PACKAGE_TRAILER_MAGIC.len();

/// `PackageTrailerType::kTerminator`.
const TRAILER_TYPE_TERMINATOR: u16 = 1;

/// Defined in Security.framework (registerStapledTicketInPackage) and documented
/// in <https://mothersruin.com/software/Archaeology/reverse/tickets.html>.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PackageTrailer {
    version: u16,
    /// The C++ enum is `uint16_t`. Its values are not limited to the ones the
    /// enum names (0 is kInvalid), so the raw value is kept.
    kind: u16,
    length: u32,
}

impl PackageTrailer {
    /// `PackageTrailer::Initialize`. Returns `None` on failure, which is the
    /// C++ result of false with every field reset.
    fn initialize(reader: &mut Reader<'_>) -> Option<PackageTrailer> {
        let version = reader.u16_le()?;
        if version != 1 {
            return None;
        }
        let kind = reader.u16_le()?;
        let length = reader.u32_le()?;
        Some(PackageTrailer {
            version,
            kind,
            length,
        })
    }

    /// `PackageTrailer::ParsePackageTrailer`. Returns `None` on failure.
    fn parse_package_trailer(trailer_span: &[u8]) -> Option<PackageTrailer> {
        if trailer_span.len() < PACKAGE_TRAILER_SIZE {
            return None;
        }
        let mut reader = Reader::new(trailer_span);
        let magic = reader.read(PACKAGE_TRAILER_MAGIC_SIZE)?;
        if magic != PACKAGE_TRAILER_MAGIC {
            return None;
        }
        PackageTrailer::initialize(&mut reader)
    }
}

/// `kMaxDecompressedXarTocSize`: 100 MiB, to stop decompression bombs.
const MAX_DECOMPRESSED_XAR_TOC_SIZE: u64 = 100 * 1024 * 1024;

/// `ParseXarHeader`.
fn parse_xar_header(buffer: &[u8]) -> Result<XarHeader, PkgTagError> {
    if buffer.len() < MIN_XAR_HEADER_SIZE {
        return Err(PkgTagError::BufferTooSmall);
    }
    let mut reader = Reader::new(buffer);
    let magic = reader
        .read(XAR_HEADER_MAGIC_SIZE)
        .ok_or(PkgTagError::InvalidXarMagic)?;
    if magic != XAR_HEADER_MAGIC {
        return Err(PkgTagError::InvalidXarMagic);
    }
    let header = (|| {
        Some(XarHeader {
            size: reader.u16_be()?,
            version: reader.u16_be()?,
            toc_length_compressed: reader.u64_be()?,
            toc_length_uncompressed: reader.u64_be()?,
            cksum_alg: reader.u32_be()?,
        })
    })()
    .ok_or(PkgTagError::InvalidXarHeader)?;
    if usize::from(header.size) < MIN_XAR_HEADER_SIZE || header.version != 1 {
        return Err(PkgTagError::InvalidXarHeader);
    }
    Ok(header)
}

/// `DecompressXarToc`. Returns the table of contents as bytes.
///
/// The C++ adds `header.size` and the compressed size as `size_t`, which wraps.
/// Here an overflow is `BufferTooSmall`: a table that large cannot be in the
/// buffer.
fn decompress_xar_toc(
    buffer: &[u8],
    header: &XarHeader,
    zlib: &dyn ZlibUncompress,
) -> Result<Vec<u8>, PkgTagError> {
    if header.toc_length_uncompressed == 0
        || header.toc_length_uncompressed > MAX_DECOMPRESSED_XAR_TOC_SIZE
    {
        return Err(PkgTagError::InvalidTocSize);
    }
    let toc_compressed_size =
        usize::try_from(header.toc_length_compressed).map_err(|_| PkgTagError::InvalidTocSize)?;
    let toc_uncompressed_size =
        usize::try_from(header.toc_length_uncompressed).map_err(|_| PkgTagError::InvalidTocSize)?;
    let toc_end = usize::from(header.size)
        .checked_add(toc_compressed_size)
        .ok_or(PkgTagError::BufferTooSmall)?;
    if buffer.len() < toc_end {
        return Err(PkgTagError::BufferTooSmall);
    }

    let compressed_toc = buffer
        .get(usize::from(header.size)..toc_end)
        .ok_or(PkgTagError::BufferTooSmall)?;
    let decompressed = zlib
        .uncompress(compressed_toc, toc_uncompressed_size)
        .ok_or(PkgTagError::TocDecompressionFailed)?;
    if decompressed.len() != toc_uncompressed_size {
        return Err(PkgTagError::TocDecompressionFailed);
    }
    Ok(decompressed)
}

/// `GetElementText`: the text of an element that has exactly one text or
/// CDATA child and nothing else.
fn get_element_text(element: &Node) -> Option<String> {
    if element.get_type() != NodeType::Element {
        return None;
    }
    let child = {
        let children = element.get_children()?;
        if children.len() != 1 {
            return None;
        }
        std::rc::Rc::clone(children.first()?)
    };
    match child.get_type() {
        NodeType::Text | NodeType::Cdata => Some(child.get_text_content().to_string()),
        NodeType::Element => None,
    }
}

/// `base::StringToUint64` for a trimmed string. One leading `+` is allowed,
/// and a `-` is not. Overflow fails.
fn string_to_uint64(text: &str) -> Option<u64> {
    let digits = text.strip_prefix('+').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.bytes().try_fold(0u64, |acc, b| {
        acc.checked_mul(10)?.checked_add(u64::from(b - b'0'))
    })
}

/// `ParseElementUint64`.
fn parse_element_uint64(element: &Node) -> Option<u64> {
    let text = get_element_text(element)?;
    string_to_uint64(trim_ascii_whitespace(&text))
}

/// Work item of the iterative walk over the table of contents. The root is
/// borrowed from the document, and the other nodes are shared.
enum Visit<'a> {
    Root(&'a Node),
    Child(Rc<Node>),
}

/// `ParseMaxHeapExtent`: the end of the furthest heap byte that the table of
/// contents describes.
fn parse_max_heap_extent(toc_xml: &str, xml: &dyn XmlDecoder) -> Result<u64, PkgTagError> {
    let doc = Document::from_utf8(xml, toc_xml).map_err(|_| PkgTagError::InvalidTocXml)?;

    let mut max_extent: u64 = 0;
    let mut stack: Vec<Visit<'_>> = vec![Visit::Root(doc.get_root())];
    while let Some(visit) = stack.pop() {
        let current: &Node = match &visit {
            Visit::Root(node) => node,
            Visit::Child(node) => node.as_ref(),
        };

        let children: Vec<Rc<Node>> = match current.get_children() {
            Some(children) => children.to_vec(),
            None => return Err(PkgTagError::InvalidTocXml),
        };
        for child in &children {
            if child.get_type() == NodeType::Element {
                stack.push(Visit::Child(Rc::clone(child)));
            }
        }

        let local_name = current.get_local_name();
        if !matches!(local_name, Some("data") | Some("checksum")) {
            continue;
        }
        let is_data = local_name == Some("data");

        let mut offset: Option<u64> = None;
        let mut size: Option<u64> = None;
        let mut length: Option<u64> = None;

        for child in &children {
            if child.get_type() != NodeType::Element {
                continue;
            }
            let Some(child_name) = child.get_local_name() else {
                continue;
            };

            let slot = match child_name {
                "offset" => &mut offset,
                "size" => &mut size,
                "length" => &mut length,
                _ => continue,
            };
            if slot.is_some() {
                return Err(PkgTagError::InvalidDescriptorNode);
            }
            *slot = Some(parse_element_uint64(child).ok_or(PkgTagError::InvalidDescriptorNode)?);
        }

        // Empty tags (e.g. `<data/>` for directories or 0-byte files) have no
        // heap allocation.
        if offset.is_none() && size.is_none() && length.is_none() {
            continue;
        }

        // Both <data> and <checksum> require <offset> and <size>.
        let (Some(offset), Some(size)) = (offset, size) else {
            return Err(PkgTagError::InvalidDescriptorNode);
        };

        // <data> elements must specify <length> (compressed size in the heap).
        if is_data && length.is_none() {
            return Err(PkgTagError::InvalidDescriptorNode);
        }

        let amount = if is_data { length.unwrap_or(0) } else { size };
        let extent = offset
            .checked_add(amount)
            .ok_or(PkgTagError::IntegerOverflow)?;
        max_extent = max_extent.max(extent);
    }

    Ok(max_extent)
}

/// `GetXarPayloadEnd`: the offset just past the XAR payload.
fn get_xar_payload_end(
    buffer: &[u8],
    xml: &dyn XmlDecoder,
    zlib: &dyn ZlibUncompress,
) -> Result<usize, PkgTagError> {
    let header = parse_xar_header(buffer)?;
    let toc = decompress_xar_toc(buffer, &header, zlib)?;
    // The C++ `std::string`, which may hold any bytes. The XML parser needs
    // UTF-8, so a TOC that is not UTF-8 is an XML error.
    let toc_text = std::str::from_utf8(&toc).map_err(|_| PkgTagError::InvalidTocXml)?;
    let max_heap_extent = parse_max_heap_extent(toc_text, xml)?;

    let payload_end = u64::from(header.size)
        .checked_add(header.toc_length_compressed)
        .and_then(|sum| sum.checked_add(max_heap_extent))
        .ok_or(PkgTagError::IntegerOverflow)?;
    let payload_end = usize::try_from(payload_end).map_err(|_| PkgTagError::IntegerOverflow)?;

    if payload_end > buffer.len() {
        return Err(PkgTagError::PayloadOutOfBounds);
    }
    Ok(payload_end)
}

/// `FindNotarizationTrailerStart`: the offset where the notarization trailer
/// starts. If there is no trailer (an unstapled .pkg), this is the buffer size.
///
/// The trailer is parsed backwards from the end of the file until a terminator
/// is found. Any other invalid state is an error.
fn find_notarization_trailer_start(buffer: &[u8]) -> Result<usize, PkgTagError> {
    if buffer.len() < PACKAGE_TRAILER_SIZE {
        return Ok(buffer.len());
    }

    let mut pos = buffer.len() - PACKAGE_TRAILER_SIZE;
    let Some(mut trailer) = PackageTrailer::parse_package_trailer(
        buffer
            .get(pos..pos + PACKAGE_TRAILER_SIZE)
            .unwrap_or_default(),
    ) else {
        return Ok(buffer.len());
    };

    // This terminates a list that starts at the end of the file and goes
    // backwards. Only one trailer type is known so far, but the format is
    // designed to support more. Tickets are applied by an Apple server, so the
    // format must stay forward compatible.
    while trailer.kind != TRAILER_TYPE_TERMINATOR {
        let prev_trailer_size = usize::try_from(u64::from(trailer.length))
            .ok()
            .and_then(|length| length.checked_add(PACKAGE_TRAILER_SIZE))
            .ok_or(PkgTagError::InvalidTrailer)?;
        if pos < prev_trailer_size {
            return Err(PkgTagError::InvalidTrailer);
        }
        pos -= prev_trailer_size;

        trailer = PackageTrailer::parse_package_trailer(
            buffer
                .get(pos..pos + PACKAGE_TRAILER_SIZE)
                .unwrap_or_default(),
        )
        .ok_or(PkgTagError::InvalidTrailer)?;
    }
    Ok(pos)
}

/// `PkgBinary`: the contents of a `.pkg`, with its tag.
struct PkgBinary {
    contents: Vec<u8>,
    xar_payload_end: usize,
    trailer_start_offset: usize,
    tag: Option<Vec<u8>>,
}

impl PkgBinary {
    /// `PkgBinary::PkgBinary`. The caller must keep the offsets in order:
    /// `xar_payload_end <= trailer_start_offset <= contents.len()`. This is
    /// the C++ CHECK_LE pair, and `create_pkg_binary` checks it first.
    fn new(contents: &[u8], xar_payload_end: usize, trailer_start_offset: usize) -> Self {
        assert!(xar_payload_end <= trailer_start_offset);
        assert!(trailer_start_offset <= contents.len());

        let tag_region = &contents[xar_payload_end..trailer_start_offset];
        let tag = match read_tag_and_offset(tag_region) {
            ReadTagResult::ValidTag { data, .. } => Some(get_tag_from_tag_string(&data)),
            ReadTagResult::NoTagFound | ReadTagResult::InvalidTag { .. } => None,
        };
        Self {
            contents: contents.to_vec(),
            xar_payload_end,
            trailer_start_offset,
            tag,
        }
    }
}

impl BinaryInterface for PkgBinary {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }

    fn set_tag(&mut self, tag: &[u8]) -> Option<Vec<u8>> {
        // `contents_.size() - trailer_start_offset_` cannot underflow: the
        // constructor checked the order of the offsets.
        let trailer_size = self.contents.len() - self.trailer_start_offset;
        let final_size = self
            .xar_payload_end
            .checked_add(tag.len())?
            .checked_add(trailer_size)?;

        let mut new_contents = Vec::with_capacity(final_size);
        new_contents.extend_from_slice(&self.contents[..self.xar_payload_end]);
        new_contents.extend_from_slice(tag);
        new_contents.extend_from_slice(&self.contents[self.trailer_start_offset..]);
        Some(new_contents)
    }
}

/// `CreatePkgBinary`: parses the entire contents of a macOS `.pkg` (XAR)
/// file. The data must cover the entire file. Returns `None` if the contents
/// are not a valid `.pkg`.
pub fn create_pkg_binary(
    contents: &[u8],
    xml: &dyn XmlDecoder,
    zlib: &dyn ZlibUncompress,
) -> Option<Box<dyn BinaryInterface>> {
    // The LOG(ERROR) calls of the C++ are not ported.
    let xar_payload_end = get_xar_payload_end(contents, xml, zlib).ok()?;
    let trailer_start = find_notarization_trailer_start(contents).ok()?;
    if xar_payload_end > trailer_start || trailer_start > contents.len() {
        return None;
    }
    Some(Box::new(PkgBinary::new(
        contents,
        xar_payload_end,
        trailer_start,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_names_match_the_cpp_names() {
        assert_eq!(
            pkg_tag_error_name(PkgTagError::BufferTooSmall),
            "kBufferTooSmall"
        );
        assert_eq!(
            pkg_tag_error_name(PkgTagError::InvalidTrailer),
            "kInvalidTrailer"
        );
    }

    #[test]
    fn uint64_accepts_one_plus_and_digits_only() {
        assert_eq!(string_to_uint64("+12"), Some(12));
        assert_eq!(string_to_uint64("0"), Some(0));
        assert_eq!(string_to_uint64("+"), None);
        assert_eq!(string_to_uint64("-1"), None);
        assert_eq!(string_to_uint64("1 2"), None);
        assert_eq!(string_to_uint64("18446744073709551616"), None);
        assert_eq!(string_to_uint64("18446744073709551615"), Some(u64::MAX));
    }

    #[test]
    fn xar_header_errors() {
        assert_eq!(parse_xar_header(&[0; 27]), Err(PkgTagError::BufferTooSmall));
        assert_eq!(
            parse_xar_header(&[0; 28]),
            Err(PkgTagError::InvalidXarMagic)
        );
        // Magic is right, but the size field is 0 and the version is 0.
        let mut buffer = vec![0u8; 28];
        buffer[..4].copy_from_slice(b"xar!");
        assert_eq!(
            parse_xar_header(&buffer),
            Err(PkgTagError::InvalidXarHeader)
        );
    }

    #[test]
    fn trailer_parse_needs_magic_and_version_one() {
        let mut span = vec![0u8; 16];
        span[..4].copy_from_slice(b"t8lr");
        span[4..6].copy_from_slice(&1u16.to_le_bytes());
        span[6..8].copy_from_slice(&TRAILER_TYPE_TERMINATOR.to_le_bytes());
        span[8..12].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            PackageTrailer::parse_package_trailer(&span),
            Some(PackageTrailer {
                version: 1,
                kind: TRAILER_TYPE_TERMINATOR,
                length: 0,
            })
        );
        span[4..6].copy_from_slice(&2u16.to_le_bytes());
        assert_eq!(PackageTrailer::parse_package_trailer(&span), None);
        assert_eq!(PackageTrailer::parse_package_trailer(&span[..15]), None);
    }

    #[test]
    fn unstapled_contents_have_no_trailer() {
        let contents = vec![7u8; 40];
        assert_eq!(find_notarization_trailer_start(&contents), Ok(40));
        assert_eq!(find_notarization_trailer_start(&contents[..4]), Ok(4));
    }

    #[test]
    fn set_tag_replaces_bytes_between_payload_and_trailer() {
        // Payload of 2 bytes, then a 3 byte tag area, then a 1 byte trailer
        // area that is not a trailer.
        let contents = vec![1, 2, 9, 9, 9, 3];
        let mut binary = PkgBinary::new(&contents, 2, 5);
        assert_eq!(binary.tag(), None);
        assert_eq!(binary.set_tag(&[5, 6]), Some(vec![1, 2, 5, 6, 3]));
    }
}
