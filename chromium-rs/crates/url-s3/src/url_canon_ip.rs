// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalizes IPv4 and IPv6 addresses: `url/url_canon_ip.h` and
//! `url/url_canon_ip.cc`.
//!
//! The C++ templates over `char` and `char16_t` are generic over
//! [`url_4::url_parse_internal::UrlUnit`] here. The logic follows the C++
//! branch by branch.

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;
use url_s1::url_canon::CanonHostInfo;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::Family;
use url_s2::url_canon_internal::is_char_of_type;
use url_s2::url_canon_internal::is_hex_char;
use url_s2::url_canon_internal::is_ipv4_char;
use url_s2::url_canon_internal::string_to_uint64_with_base;
use url_s2::url_canon_internal::CHAR_DEC;
use url_s2::url_canon_internal::CHAR_HEX;
use url_s2::url_canon_internal::CHAR_OCT;

/// Converts a length or offset to the `int` that `Component` uses. Only inputs
/// longer than 2 GiB reach the clamp.
fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The code of the unit at `i`, or `None` past the end.
fn code_at<T: UrlUnit>(text: &[T], i: usize) -> Option<u32> {
    text.get(i).map(|unit| unit.code())
}

/// The byte at `i` of an address, or 0 past the end. Addresses are always
/// 16 bytes long where this is used.
fn byte_at(address: &[u8], i: usize) -> u8 {
    address.get(i).copied().unwrap_or(0)
}

/// `BaseForType`: converts one of the character types that represent a
/// numerical base to the base.
pub(crate) fn base_for_type(ty: u8) -> u8 {
    match ty {
        CHAR_HEX => 16,
        CHAR_DEC => 10,
        CHAR_OCT => 8,
        _ => 0,
    }
}

/// `IPv4ComponentToNumber`: converts one IPv4 component to a 32-bit number,
/// checking for overflow. Returns `Ipv4` if the number is valid, `Broken` if it
/// is numeric but too large, and `Neutral` if it is not numeric.
pub(crate) fn ipv4_component_to_number<T: UrlUnit>(component: &[T], number: &mut u32) -> Family {
    // Empty components are considered non-numeric.
    let Some(first) = code_at(component, 0) else {
        return Family::Neutral;
    };
    let len = component.len();
    // Figure out the base.
    let mut base = CHAR_DEC;
    let mut base_prefix_len = 0usize;
    if first == u32::from(b'0') {
        // Either hex or dec, or a standalone zero.
        if len == 1 {
            base = CHAR_DEC;
        } else if matches!(code_at(component, 1), Some(0x58 | 0x78)) {
            base = CHAR_HEX;
            base_prefix_len = 2;
        } else {
            base = CHAR_OCT;
            base_prefix_len = 1;
        }
    }
    // Extend the prefix to consume all leading zeros.
    while base_prefix_len < len && code_at(component, base_prefix_len) == Some(u32::from(b'0')) {
        base_prefix_len += 1;
    }
    // Put the component, minus any base prefix, into a buffer for the number
    // parser. Leading zeros are gone, so a full buffer overflows 32 bits.
    const MAX_COMPONENT_LEN: usize = 16;
    let mut buf: Vec<u8> = Vec::with_capacity(MAX_COMPONENT_LEN);
    let mut may_be_broken_octal = false;
    for unit in component.get(base_prefix_len..).unwrap_or(&[]) {
        let code = unit.code();
        if code >= 0x80 {
            return Family::Neutral;
        }
        // The input is 7-bit, so this cast is exact.
        let input = code as u8;
        // Validate that this character is OK for the given base.
        if !is_char_of_type(input, base) {
            if is_char_of_type(input, CHAR_DEC) {
                // Entirely numeric components with leading 0s that aren't octal
                // are considered broken.
                may_be_broken_octal = true;
            } else {
                return Family::Neutral;
            }
        }
        // Fill the buffer, if there is space. This lets every character be
        // checked, even those that do not fit.
        if buf.len() < MAX_COMPONENT_LEN {
            buf.push(input);
        }
    }
    if may_be_broken_octal {
        return Family::Broken;
    }
    // A 64-bit number: no hex, decimal or octal number of 16 characters
    // overflows it.
    let num = string_to_uint64_with_base(&buf, base_for_type(base));
    // Check for 32-bit overflow.
    let Ok(num) = u32::try_from(num) else {
        return Family::Broken;
    };
    // No overflow.
    *number = num;
    Family::Ipv4
}

/// `DoIPv4AddressToNumber`: see [`ipv4_address_to_number`]. `address` must hold
/// at least 4 bytes, as the C++ `DCHECK` says.
pub(crate) fn do_ipv4_address_to_number<T: UrlUnit>(
    host_view: &[T],
    address: &mut [u8],
    num_ipv4_components: &mut i32,
) -> Family {
    // Ignore terminal dot, if present.
    let mut host_view = host_view;
    if let Some((last, rest)) = host_view.split_last() {
        if last.code() == u32::from(b'.') {
            host_view = rest;
        }
    }
    // Do nothing if empty.
    if host_view.is_empty() {
        return Family::Neutral;
    }

    // Read the component values. The first `existing_components` of them are
    // filled front to back, starting with the last component, so that the
    // parse stops early when the last component is not a number.
    let mut component_values = [0u32; 4];
    let mut existing_components = 0usize;
    let mut current_component_end = host_view.len();
    let mut current_position = current_component_end;
    loop {
        // If this is not the first character of a component, go to the
        // previous character.
        if current_position != 0
            && code_at(host_view, current_position - 1) != Some(u32::from(b'.'))
        {
            current_position -= 1;
            continue;
        }

        let component = host_view
            .get(current_position..current_component_end)
            .unwrap_or(&[]);
        let Some(slot) = component_values.get_mut(existing_components) else {
            return Family::Broken;
        };
        let family = ipv4_component_to_number(component, slot);

        // Neutral for the last component is not an IPv4 address. Neutral for
        // any other component is a broken IPv4 address.
        if family == Family::Neutral && existing_components == 0 {
            return Family::Neutral;
        }
        if family != Family::Ipv4 {
            return Family::Broken;
        }

        existing_components += 1;

        // This is the final component, so nothing else to do.
        if current_position == 0 {
            break;
        }

        // More than 4 components is not an IPv4 address.
        if existing_components == 4 {
            return Family::Broken;
        }

        current_component_end = current_position - 1;
        current_position -= 1;
    }
    if existing_components == 0 {
        return Family::Neutral;
    }

    // Fill out the 4-component address. First, all components but the last,
    // each of which must fit in 8 bits.
    for i in (1..existing_components).rev() {
        let Some(&value) = component_values.get(i) else {
            return Family::Broken;
        };
        if value > u32::from(u8::MAX) {
            return Family::Broken;
        }
        let Some(slot) = address.get_mut(existing_components - i - 1) else {
            return Family::Broken;
        };
        *slot = value as u8;
    }

    let mut last_value = component_values[0];
    for i in (existing_components..=4).rev() {
        let Some(slot) = address.get_mut(i - 1) else {
            return Family::Broken;
        };
        *slot = last_value as u8;
        last_value >>= 8;
    }

    // If the last component has residual bits, it overflowed.
    if last_value != 0 {
        return Family::Broken;
    }

    // Tell the caller how many components there were.
    *num_ipv4_components = to_i32(existing_components);

    // Success.
    Family::Ipv4
}

/// `IPv4AddressToNumber`: converts an IPv4 address to a 32-bit number in
/// network order. `address` must hold at least 4 bytes.
///
/// Returns `Ipv4` on success, `Broken` if the input looks like an IPv4 address
/// but overflows, and `Neutral` if it cannot be an IPv4 address. On success,
/// `num_ipv4_components` is the number of components.
pub fn ipv4_address_to_number<T: UrlUnit>(
    host_view: &[T],
    address: &mut [u8],
    num_ipv4_components: &mut i32,
) -> Family {
    do_ipv4_address_to_number(host_view, address, num_ipv4_components)
}

/// `IPv6Parsed`: the main components of an IPv6 literal, such as `aa` and `bb`
/// in `[::aa:bb]`. See the examples in the C++ header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IPv6Parsed {
    /// Up to 8 hex components, colon separated.
    pub hex_components: [Component; 8],
    /// The count of hex components present, from 0 to 8.
    pub num_hex_components: u8,
    /// The index of the hex component that the `::` contraction precedes, or -1.
    pub index_of_contraction: i32,
    /// The range of characters that are an IPv4 literal.
    pub ipv4_component: Component,
}

impl Default for IPv6Parsed {
    fn default() -> Self {
        let mut parsed = Self {
            hex_components: [Component::default(); 8],
            num_hex_components: 0,
            index_of_contraction: -1,
            ipv4_component: Component::default(),
        };
        parsed.reset();
        parsed
    }
}

impl IPv6Parsed {
    /// Zeroes the parse information.
    pub fn reset(&mut self) {
        self.num_hex_components = 0;
        self.index_of_contraction = -1;
        self.ipv4_component = Component::default();
    }
}

/// `DoParseIPv6`: parses the inside of an IPv6 literal. Returns false if the
/// input is not an IPv6 literal.
pub fn do_parse_ipv6<T: UrlUnit>(host: &[T], parsed: &mut IPv6Parsed) -> bool {
    // Zero out the info.
    parsed.reset();

    if host.is_empty() {
        return false;
    }

    let end = host.len();
    // Start of the current component.
    let mut cur_component_begin = 0usize;

    // Scan the input for hex components, "::" contractions and IPv4 components.
    let mut i = 0usize;
    loop {
        let is_colon = code_at(host, i) == Some(u32::from(b':'));
        let is_contraction = is_colon && code_at(host, i + 1) == Some(u32::from(b':'));

        // The current component ends at a colon (a separator between hex
        // components, or the start of a contraction), or at the end of input.
        if is_colon || i == end {
            let component_len = i - cur_component_begin;

            // A component has at most 4 hex digits.
            if component_len > 4 {
                return false;
            }

            // Empty components are not allowed, except for a contraction at
            // the start or end of the input.
            if component_len == 0
                && !((is_contraction && i == 0)
                    || (i == end
                        && parsed.index_of_contraction == i32::from(parsed.num_hex_components)))
            {
                return false;
            }

            // Add the hex component to the list.
            if component_len > 0 {
                // There can be at most 8 components.
                if parsed.num_hex_components >= 8 {
                    return false;
                }
                let Some(slot) = parsed
                    .hex_components
                    .get_mut(usize::from(parsed.num_hex_components))
                else {
                    return false;
                };
                *slot = Component::new(to_i32(cur_component_begin), to_i32(component_len));
                parsed.num_hex_components += 1;
            }
        }

        if i == end {
            // Reached the end of the input.
            break;
        }

        // A "::" contraction. There can be at most one in the literal.
        if is_contraction {
            if parsed.index_of_contraction != -1 {
                return false;
            }
            parsed.index_of_contraction = i32::from(parsed.num_hex_components);
            // Consume the colon that was peeked at.
            i += 1;
        }

        if is_colon {
            // Colons separate components, so the next one starts after this.
            cur_component_begin = i + 1;
        } else {
            let Some(code) = code_at(host, i) else {
                return false;
            };
            if code >= 0x80 {
                // Not ASCII.
                return false;
            }
            let ch = code as u8;
            if !is_hex_char(ch) {
                // Regular components are hex numbers. A component can also be
                // part of an IPv4 address in dotted form.
                if is_ipv4_char(ch) {
                    // An IPv4 address can only be at the end, so the rest of the
                    // input is one. It is parsed separately.
                    parsed.ipv4_component = Component::new(
                        to_i32(cur_component_begin),
                        to_i32(end - cur_component_begin),
                    );
                    break;
                }
                // Neither a hex digit nor an IPv4 character.
                return false;
            }
        }
        i += 1;
    }

    true
}

/// `CheckIPv6ComponentsSize`: checks that the components of `parsed` add up to
/// 128 bits. Returns the size of the contraction in bytes, or `None` if they do
/// not add up.
pub fn check_ipv6_components_size(parsed: &IPv6Parsed) -> Option<i32> {
    // Each group of four hex digits contributes 16 bits.
    let mut num_bytes_without_contraction = i32::from(parsed.num_hex_components) * 2;

    // An embedded IPv4 address contributes 32 bits.
    if parsed.ipv4_component.is_valid() {
        num_bytes_without_contraction += 4;
    }

    // The `::` contraction is 16 - num_bytes_without_contraction bytes, but at
    // least 2.
    let mut num_bytes_of_contraction = 0;
    if parsed.index_of_contraction != -1 {
        num_bytes_of_contraction = (16 - num_bytes_without_contraction).max(2);
    }

    // Check that the numbers add up.
    if num_bytes_without_contraction + num_bytes_of_contraction != 16 {
        return None;
    }
    Some(num_bytes_of_contraction)
}

/// `IPv6HexComponentToNumber`: converts a hex component of at most 4 digits.
/// Callers have checked that every character is a hex digit.
pub(crate) fn ipv6_hex_component_to_number<T: UrlUnit>(component: &[T]) -> u16 {
    // Copy the hex string into an ASCII buffer. It has at most 4 digits.
    let buf: Vec<u8> = component
        .iter()
        .take(4)
        .map(|unit| unit.code() as u8)
        .collect();
    // Overflow is not possible: 4 hex digits fit in 16 bits.
    string_to_uint64_with_base(&buf, 16) as u16
}

/// `DoIPv6AddressToNumber`: see [`ipv6_address_to_number`]. `address` must hold
/// at least 16 bytes.
pub(crate) fn do_ipv6_address_to_number<T: UrlUnit>(host_view: &[T], address: &mut [u8]) -> bool {
    // Make sure the component is bounded by '[' and ']'.
    let length = host_view.len();
    if code_at(host_view, 0) != Some(u32::from(b'['))
        || code_at(host_view, length.wrapping_sub(1)) != Some(u32::from(b']'))
    {
        return false;
    }

    // Exclude the square brackets.
    let Some(trimmed) = host_view.get(1..length - 1) else {
        return false;
    };

    // Parse the address: where the colon-separated hex components are, the
    // `::` contraction, and the embedded IPv4 address.
    let mut ipv6_parsed = IPv6Parsed::default();
    if !do_parse_ipv6(trimmed, &mut ipv6_parsed) {
        return false;
    }

    // Check the size, which also gives the number of zero bytes that the
    // contraction stands for.
    let Some(num_bytes_of_contraction) = check_ipv6_components_size(&ipv6_parsed) else {
        return false;
    };

    let mut cur_index_in_address = 0usize;

    // Go through the hex components and the contraction, in order.
    let num_hex = usize::from(ipv6_parsed.num_hex_components);
    for i in 0..=num_hex {
        // The contraction goes before the component it precedes.
        if i32::try_from(i) == Ok(ipv6_parsed.index_of_contraction) {
            for _ in 0..num_bytes_of_contraction {
                let Some(slot) = address.get_mut(cur_index_in_address) else {
                    return false;
                };
                *slot = 0;
                cur_index_in_address += 1;
            }
        }
        // Then the value of the hex component, in network order.
        if i != num_hex {
            let Some(component) = ipv6_parsed.hex_components.get(i) else {
                return false;
            };
            let Some(text) = component.as_view_on(trimmed) else {
                return false;
            };
            let number = ipv6_hex_component_to_number(text);
            let Some(pair) = address.get_mut(cur_index_in_address..cur_index_in_address + 2) else {
                return false;
            };
            pair[0] = ((number & 0xFF00) >> 8) as u8;
            pair[1] = (number & 0x00FF) as u8;
            cur_index_in_address += 2;
        }
    }

    // An embedded IPv4 address becomes a 32-bit number at the end.
    if ipv6_parsed.ipv4_component.is_valid() {
        let mut num_ipv4_components = 0;
        // The component's last character, which must not be a dot.
        let Some(ipv4_text) = ipv6_parsed.ipv4_component.as_view_on(trimmed) else {
            return false;
        };
        let trailing_dot = ipv4_text
            .last()
            .is_some_and(|unit| unit.code() == u32::from(b'.'));
        // The URL standard requires the embedded IPv4 address to be made of
        // 4 parts, without a terminal dot.
        let Some(rest) = address.get_mut(cur_index_in_address..) else {
            return false;
        };
        if do_ipv4_address_to_number(ipv4_text, rest, &mut num_ipv4_components) != Family::Ipv4 {
            return false;
        }
        if num_ipv4_components != 4 || trailing_dot {
            return false;
        }
    }

    true
}

/// `IPv6AddressToNumber`: converts an IPv6 address to a 128-bit number in
/// network order. Returns false if the input is not an IPv6 address. The input
/// must be enclosed in square brackets, as in `[::1]`. `address` must hold at
/// least 16 bytes.
pub fn ipv6_address_to_number<T: UrlUnit>(host_view: &[T], address: &mut [u8]) -> bool {
    do_ipv6_address_to_number(host_view, address)
}

/// `AppendIPv4Address`: writes an IPv4 address in dotted decimal. `address`
/// must hold at least 4 bytes.
pub fn append_ipv4_address(address: &[u8], output: &mut CanonOutput) {
    for i in 0..4 {
        output.append(byte_at(address, i).to_string().as_bytes());
        if i != 3 {
            output.push_back(b'.');
        }
    }
}

/// `ChooseIPv6ContractionRange`: finds the longest run of zero bytes, which is
/// at least 16 bits. On a tie the first run is chosen. The range is invalid if
/// there is no such run.
pub(crate) fn choose_ipv6_contraction_range(address: &[u8]) -> Component {
    // The longest run of zeros so far.
    let mut max_range = Component::default();
    // The current run of zeros.
    let mut cur_range = Component::default();

    for i in (0..16).step_by(2) {
        // A 16-bit zero.
        let is_zero = byte_at(address, i) == 0 && byte_at(address, i + 1) == 0;

        if is_zero {
            // Add the zero to the current run, or start one.
            if !cur_range.is_valid() {
                cur_range = Component::new(to_i32(i), 0);
            }
            cur_range.len += 2;
        }

        if !is_zero || i == 14 {
            // A run has just ended. It is a candidate if it is longer than 16
            // bits.
            if cur_range.len > 2 && cur_range.len > max_range.len {
                max_range = cur_range;
            }
            cur_range = Component::default();
        }
    }
    max_range
}

/// `AppendIPv6Address`: writes an IPv6 address in the text form of
/// draft-kawamura-ipv6-text-representation. `address` must hold 16 bytes.
pub fn append_ipv6_address(address: &[u8], output: &mut CanonOutput) {
    // Find where the `::` contraction goes, if any.
    let contraction_range = choose_ipv6_contraction_range(address);

    let mut i = 0usize;
    while i <= 14 {
        let begin = usize::try_from(contraction_range.begin).unwrap_or(usize::MAX);
        if i == begin && contraction_range.len > 0 {
            // Skip over the contraction.
            if i == 0 {
                output.push_back(b':');
            }
            output.push_back(b':');
            i = usize::try_from(contraction_range.end()).unwrap_or(16);
        } else {
            // The next 16 bits.
            let x = u32::from(byte_at(address, i)) << 8 | u32::from(byte_at(address, i + 1));
            i += 2;

            // A 16-bit number has at most 4 hex digits.
            output.append(format!("{x:x}").as_bytes());

            // A colon after each number, except the last.
            if i < 16 {
                output.push_back(b':');
            }
        }
    }
}

/// `CanonHostInfo::AddressSpan`: the bytes of the address that are in use.
///
/// `CanonHostInfo` is defined in `url-s1`, so this is a function, not a method.
pub fn address_span(host_info: &CanonHostInfo) -> &[u8] {
    host_info
        .address
        .get(..host_info.address_length())
        .unwrap_or(&[])
}

/// `DoCanonicalizeIPv4Address`. Returns true if the result is final: an IPv4
/// address, or broken. Returns false if the input could be IPv6 or a host name.
fn do_canonicalize_ipv4_address<T: UrlUnit>(
    host_view: &[T],
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) -> bool {
    host_info.family = ipv4_address_to_number(
        host_view,
        &mut host_info.address,
        &mut host_info.num_ipv4_components,
    );

    match host_info.family {
        Family::Ipv4 => {
            // Definitely an IPv4 address.
            host_info.out_host.begin = to_i32(output.length());
            append_ipv4_address(&host_info.address, output);
            host_info.out_host.len = to_i32(output.length()) - host_info.out_host.begin;
            true
        }
        // Definitely broken.
        Family::Broken => true,
        // Could be IPv6 or a host name.
        _ => false,
    }
}

/// `DoCanonicalizeIPv6Address`. Returns true if the result is final: an IPv6
/// address, or broken. Returns false if the input could be IPv4 or a host name.
fn do_canonicalize_ipv6_address<T: UrlUnit>(
    host_view: &[T],
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) -> bool {
    // Turn the address into a 128-bit number.
    if !ipv6_address_to_number(host_view, &mut host_info.address) {
        // Look for characters that only an IPv6 address has.
        for unit in host_view {
            match unit.code() {
                0x5b | 0x5d | 0x3a => {
                    // '[', ']' and ':'
                    host_info.family = Family::Broken;
                    return true;
                }
                _ => {}
            }
        }

        // No such characters: an IPv4 address or a host name.
        host_info.family = Family::Neutral;
        return false;
    }

    host_info.out_host.begin = to_i32(output.length());
    output.push_back(b'[');
    append_ipv6_address(&host_info.address, output);
    output.push_back(b']');
    host_info.out_host.len = to_i32(output.length()) - host_info.out_host.begin;

    host_info.family = Family::Ipv6;
    true
}

/// `CanonicalizeIPAddress`: canonicalizes `host_view` as an IPv4 or IPv6
/// address, and writes it to `output` if it is one. The family in `host_info`
/// says what was found: a host name is `Neutral`.
pub fn canonicalize_ip_address<T: UrlUnit>(
    host_view: &[T],
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    if do_canonicalize_ipv4_address(host_view, output, host_info) {
        return;
    }
    // The result is not final, so try IPv6.
    do_canonicalize_ipv6_address(host_view, output, host_info);
}

/// `CanonicalizeIPv6Address`: canonicalizes `host_view` as an IPv6 address only.
pub fn canonicalize_ipv6_address<T: UrlUnit>(
    host_view: &[T],
    output: &mut CanonOutput,
    host_info: &mut CanonHostInfo,
) {
    do_canonicalize_ipv6_address(host_view, output, host_info);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ipv4(text: &str) -> (Family, [u8; 4], i32) {
        let mut address = [0u8; 16];
        let mut components = 0;
        let family = ipv4_address_to_number(text.as_bytes(), &mut address, &mut components);
        let mut out = [0u8; 4];
        out.copy_from_slice(&address[..4]);
        (family, out, components)
    }

    fn canon(text: &str) -> (Family, String) {
        let mut output = CanonOutput::new();
        let mut info = CanonHostInfo::default();
        canonicalize_ip_address(text.as_bytes(), &mut output, &mut info);
        (
            info.family,
            String::from_utf8_lossy(output.view()).into_owned(),
        )
    }

    #[test]
    fn ipv4_forms() {
        assert_eq!(ipv4("1.2.3.4"), (Family::Ipv4, [1, 2, 3, 4], 4));
        assert_eq!(ipv4("1.2.3.4."), (Family::Ipv4, [1, 2, 3, 4], 4));
        assert_eq!(ipv4("0x7f.1"), (Family::Ipv4, [127, 0, 0, 1], 2));
        assert_eq!(ipv4("010.0.0.1"), (Family::Ipv4, [8, 0, 0, 1], 4));
        assert_eq!(ipv4("4294967295").0, Family::Ipv4);
        assert_eq!(ipv4("4294967296").0, Family::Broken);
        assert_eq!(ipv4("1.2.3.4.5").0, Family::Broken);
        assert_eq!(ipv4("09.0.0.1").0, Family::Broken);
        assert_eq!(ipv4("example.com").0, Family::Neutral);
        assert_eq!(ipv4("").0, Family::Neutral);
    }

    #[test]
    fn canonicalizes_ipv4() {
        assert_eq!(canon("0x7f.1"), (Family::Ipv4, "127.0.0.1".to_string()));
        assert_eq!(canon("example.com").0, Family::Neutral);
        assert_eq!(canon("1.2.3.4.5").0, Family::Broken);
    }

    #[test]
    fn canonicalizes_ipv6() {
        assert_eq!(canon("[::1]"), (Family::Ipv6, "[::1]".to_string()));
        assert_eq!(
            canon("[1:2::3:4:5]"),
            (Family::Ipv6, "[1:2::3:4:5]".to_string())
        );
        assert_eq!(
            canon("[::ffff:192.168.0.1]"),
            (Family::Ipv6, "[::ffff:c0a8:1]".to_string())
        );
        assert_eq!(canon("[1::]"), (Family::Ipv6, "[1::]".to_string()));
        assert_eq!(
            canon("[1:2:3:4:5:6:7:8]"),
            (Family::Ipv6, "[1:2:3:4:5:6:7:8]".to_string())
        );
        assert_eq!(canon("[1::2::3]").0, Family::Broken);
        assert_eq!(canon("[1:2:3:4:5:6:7:8:9]").0, Family::Broken);
        assert_eq!(canon("[fg::1]").0, Family::Broken);
    }

    #[test]
    fn parses_ipv6_components() {
        let mut parsed = IPv6Parsed::default();
        assert!(do_parse_ipv6("::aa:bb".as_bytes(), &mut parsed));
        assert_eq!(parsed.num_hex_components, 2);
        assert_eq!(parsed.hex_components[0], Component::new(2, 2));
        assert_eq!(parsed.hex_components[1], Component::new(5, 2));
        assert_eq!(parsed.index_of_contraction, 0);
        assert_eq!(parsed.ipv4_component, Component::default());
    }
}
