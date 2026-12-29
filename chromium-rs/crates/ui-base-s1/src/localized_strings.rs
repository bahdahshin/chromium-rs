// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/l10n/localized_strings.h`: the functions that get a
//! localized string and fill in its placeholders.
//!
//! The header has no `.cc` in this slice. Its functions need the resource
//! bundle and ICU, which are not ported. They are therefore a trait,
//! [`StringResources`], that the caller implements. The convenience functions
//! of the header are default methods of that trait, and they all go through the
//! required methods.
//!
//! Strings are `Vec<u16>` for UTF-16 and `String` for UTF-8, as the C++
//! `std::u16string` and `std::string`.

/// The localized strings of the application, as `l10n_util` gets them.
pub trait StringResources {
    /// `GetStringUTF16`: the string for `message_id`, in UTF-16.
    fn string_utf16(&self, message_id: i32) -> Vec<u16>;

    /// `FormatString`: replaces `$i` with `replacements[i - 1]` for every
    /// placeholder that has a replacement, and `$$` with `$`. When `offsets` is
    /// given, it gets the start of each replaced text, ordered by parameter.
    fn format_string(
        &self,
        format_string: &[u16],
        replacements: &[Vec<u16>],
        offsets: Option<&mut Vec<usize>>,
    ) -> Vec<u16>;

    /// `GetPluralStringFUTF16`: the message, with ICU plural rules applied to
    /// `number`.
    fn plural_string_utf16(&self, message_id: i32, number: i64) -> Vec<u16>;

    /// `GetSingleOrMultipleStringUTF16`: the message for `single`, `multiple`,
    /// or `other`, as chosen by `is_multiple`.
    fn single_or_multiple_string_utf16(&self, message_id: i32, is_multiple: bool) -> Vec<u16>;

    /// `GetStringUTF8`: the string for `message_id`, in UTF-8.
    fn get_string_utf8(&self, message_id: i32) -> String {
        String::from_utf16_lossy(&self.string_utf16(message_id))
    }

    /// `GetStringUTF16`: the same as [`StringResources::string_utf16`].
    fn get_string_utf16(&self, message_id: i32) -> Vec<u16> {
        self.string_utf16(message_id)
    }

    /// `GetStringFUTF16` with a list of replacements.
    fn get_string_f_utf16(
        &self,
        message_id: i32,
        replacements: &[Vec<u16>],
        offsets: Option<&mut Vec<usize>>,
    ) -> Vec<u16> {
        let format = self.string_utf16(message_id);
        self.format_string(&format, replacements, offsets)
    }

    /// `GetStringFUTF16Int`: the message with one integer as its parameter. The C++
    /// `int` and `int64_t` overloads both format the number, so one function
    /// serves both.
    fn get_string_f_utf16_int(&self, message_id: i32, value: i64) -> Vec<u16> {
        let replacement: Vec<u16> = value.to_string().encode_utf16().collect();
        self.get_string_f_utf16(message_id, &[replacement], None)
    }

    /// `GetStringFUTF16(message_id, a)`: the message with one parameter.
    fn get_string_f_utf16_1(&self, message_id: i32, a: &[u16]) -> Vec<u16> {
        self.get_string_f_utf16(message_id, &[a.to_vec()], None)
    }

    /// `GetStringFUTF16(message_id, a, b)`.
    fn get_string_f_utf16_2(&self, message_id: i32, a: &[u16], b: &[u16]) -> Vec<u16> {
        self.get_string_f_utf16(message_id, &[a.to_vec(), b.to_vec()], None)
    }

    /// `GetStringFUTF16(message_id, a, b, c)`.
    fn get_string_f_utf16_3(&self, message_id: i32, a: &[u16], b: &[u16], c: &[u16]) -> Vec<u16> {
        self.get_string_f_utf16(message_id, &[a.to_vec(), b.to_vec(), c.to_vec()], None)
    }

    /// `GetStringFUTF16(message_id, a, b, c, d)`.
    fn get_string_f_utf16_4(
        &self,
        message_id: i32,
        a: &[u16],
        b: &[u16],
        c: &[u16],
        d: &[u16],
    ) -> Vec<u16> {
        self.get_string_f_utf16(
            message_id,
            &[a.to_vec(), b.to_vec(), c.to_vec(), d.to_vec()],
            None,
        )
    }

    /// `GetStringFUTF16(message_id, a, b, c, d, e)`.
    fn get_string_f_utf16_5(
        &self,
        message_id: i32,
        a: &[u16],
        b: &[u16],
        c: &[u16],
        d: &[u16],
        e: &[u16],
    ) -> Vec<u16> {
        self.get_string_f_utf16(
            message_id,
            &[a.to_vec(), b.to_vec(), c.to_vec(), d.to_vec(), e.to_vec()],
            None,
        )
    }

    /// `GetStringFUTF16(message_id, a, size_t* offset)`: the message with one
    /// parameter, and the start of that parameter in the result. If the format
    /// gives no offset, `offset` is left unchanged. The C++ reads `offsets[0]`
    /// there, which is out of bounds.
    fn get_string_f_utf16_offset(
        &self,
        message_id: i32,
        a: &[u16],
        offset: &mut usize,
    ) -> Vec<u16> {
        let mut offsets = Vec::new();
        let result = self.get_string_f_utf16(message_id, &[a.to_vec()], Some(&mut offsets));
        if let Some(&first) = offsets.first() {
            *offset = first;
        }
        result
    }

    /// `GetStringFUTF16(message_id, a, b, std::vector<size_t>* offsets)`.
    fn get_string_f_utf16_2_offsets(
        &self,
        message_id: i32,
        a: &[u16],
        b: &[u16],
        offsets: Option<&mut Vec<usize>>,
    ) -> Vec<u16> {
        self.get_string_f_utf16(message_id, &[a.to_vec(), b.to_vec()], offsets)
    }

    /// `GetStringFUTF8(message_id, a)`.
    fn get_string_f_utf8_1(&self, message_id: i32, a: &[u16]) -> String {
        String::from_utf16_lossy(&self.get_string_f_utf16_1(message_id, a))
    }

    /// `GetStringFUTF8(message_id, a, b)`.
    fn get_string_f_utf8_2(&self, message_id: i32, a: &[u16], b: &[u16]) -> String {
        String::from_utf16_lossy(&self.get_string_f_utf16_2(message_id, a, b))
    }

    /// `GetStringFUTF8(message_id, a, b, c)`.
    fn get_string_f_utf8_3(&self, message_id: i32, a: &[u16], b: &[u16], c: &[u16]) -> String {
        String::from_utf16_lossy(&self.get_string_f_utf16_3(message_id, a, b, c))
    }

    /// `GetStringFUTF8(message_id, a, b, c, d)`.
    fn get_string_f_utf8_4(
        &self,
        message_id: i32,
        a: &[u16],
        b: &[u16],
        c: &[u16],
        d: &[u16],
    ) -> String {
        String::from_utf16_lossy(&self.get_string_f_utf16_4(message_id, a, b, c, d))
    }

    /// `GetPluralStringFUTF8`: the plural message in UTF-8.
    fn get_plural_string_f_utf8(&self, message_id: i32, number: i64) -> String {
        String::from_utf16_lossy(&self.plural_string_utf16(message_id, number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A resource set that has one message with a placeholder, and one without.
    struct TestStrings;

    impl StringResources for TestStrings {
        fn string_utf16(&self, message_id: i32) -> Vec<u16> {
            let text = match message_id {
                1 => "Hello World!",
                2 => "Hello, $1. Your number is $2.",
                _ => "",
            };
            text.encode_utf16().collect()
        }

        fn format_string(
            &self,
            format_string: &[u16],
            replacements: &[Vec<u16>],
            offsets: Option<&mut Vec<usize>>,
        ) -> Vec<u16> {
            let mut out = Vec::new();
            let mut starts = vec![0usize; replacements.len()];
            let mut i = 0;
            while i < format_string.len() {
                let c = format_string[i];
                if c == u16::from(b'$') && i + 1 < format_string.len() {
                    let next = format_string[i + 1];
                    if next == u16::from(b'$') {
                        out.push(u16::from(b'$'));
                        i += 2;
                        continue;
                    }
                    if (u16::from(b'1')..=u16::from(b'9')).contains(&next) {
                        let index = usize::from(next - u16::from(b'1'));
                        if index < replacements.len() {
                            starts[index] = out.len();
                            out.extend_from_slice(&replacements[index]);
                            i += 2;
                            continue;
                        }
                        // No replacement for this placeholder: it stays as it is.
                    }
                }
                out.push(c);
                i += 1;
            }
            if let Some(offsets) = offsets {
                *offsets = starts;
            }
            out
        }

        fn plural_string_utf16(&self, _message_id: i32, number: i64) -> Vec<u16> {
            utf16(&format!("{number} items"))
        }

        fn single_or_multiple_string_utf16(
            &self,
            _message_id: i32,
            _is_multiple: bool,
        ) -> Vec<u16> {
            Vec::new()
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn get_string_utf8_and_utf16() {
        assert_eq!(TestStrings.get_string_utf8(1), "Hello World!");
        assert_eq!(TestStrings.get_string_utf16(1), utf16("Hello World!"));
    }

    #[test]
    fn format_with_placeholders_and_offsets() {
        let mut offsets = Vec::new();
        let text =
            TestStrings.get_string_f_utf16(2, &[utf16("chrome"), utf16("10")], Some(&mut offsets));
        assert_eq!(
            String::from_utf16_lossy(&text),
            "Hello, chrome. Your number is 10."
        );
        assert_eq!(offsets, vec![7, 30]);
    }

    #[test]
    fn fixed_arity_overloads_and_utf8() {
        assert_eq!(
            TestStrings.get_string_f_utf16_2(2, &utf16("chrome"), &utf16("10")),
            utf16("Hello, chrome. Your number is 10.")
        );
        assert_eq!(
            TestStrings.get_string_f_utf16_1(2, &utf16("chrome")),
            utf16("Hello, chrome. Your number is $2.")
        );
        assert_eq!(
            TestStrings.get_string_f_utf8_2(2, &utf16("a"), &utf16("b")),
            "Hello, a. Your number is b."
        );
        // The 3-, 4- and 5-parameter overloads fall through to the list form, so
        // the placeholders that have no value stay as they are.
        assert_eq!(
            TestStrings.get_string_f_utf16_3(2, &utf16("a"), &utf16("b"), &utf16("c")),
            utf16("Hello, a. Your number is b.")
        );
        assert_eq!(
            TestStrings.get_string_f_utf8_4(2, &utf16("a"), &utf16("b"), &utf16("c"), &utf16("d")),
            "Hello, a. Your number is b."
        );
        assert_eq!(
            TestStrings.get_string_f_utf16_5(
                1,
                &utf16("a"),
                &utf16("b"),
                &utf16("c"),
                &utf16("d"),
                &utf16("e")
            ),
            utf16("Hello World!")
        );
        assert_eq!(
            TestStrings.get_string_f_utf8_3(1, &utf16("a"), &utf16("b"), &utf16("c")),
            "Hello World!"
        );
        assert_eq!(TestStrings.get_plural_string_f_utf8(3, 2), "2 items");
    }

    #[test]
    fn offset_overloads() {
        // "Hello, " is 7 characters, and "chrome" is 6, so the second
        // parameter starts at 30.
        let mut offset = 0usize;
        let text = TestStrings.get_string_f_utf16_offset(2, &utf16("chrome"), &mut offset);
        assert_eq!(
            String::from_utf16_lossy(&text),
            "Hello, chrome. Your number is $2."
        );
        assert_eq!(offset, 7);

        let mut offsets = Vec::new();
        let text = TestStrings.get_string_f_utf16_2_offsets(
            2,
            &utf16("chrome"),
            &utf16("10"),
            Some(&mut offsets),
        );
        assert_eq!(
            String::from_utf16_lossy(&text),
            "Hello, chrome. Your number is 10."
        );
        assert_eq!(offsets, vec![7, 30]);
    }

    #[test]
    fn dollar_dollar_and_integer_parameter() {
        // Consecutive '$' characters override any placeholder functionality.
        let formatted = TestStrings.format_string(&utf16("You owe me $$1."), &[], None);
        assert_eq!(String::from_utf16_lossy(&formatted), "You owe me $1.");
        let with_int = TestStrings.get_string_f_utf16_int(2, 20);
        assert_eq!(
            String::from_utf16_lossy(&with_int),
            "Hello, 20. Your number is $2."
        );
    }
}
