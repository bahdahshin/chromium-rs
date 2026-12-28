// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/updater/tools/tag_main.cc`: the command-line tool that reads or
//! writes the tag of an updater binary.
//!
//! The C++ `tagging::BinaryReadTagString` and `tagging::BinaryWriteTag` read
//! and write the file. They are the [`TagFileOps`] trait here, since the file
//! formats are not in this crate. Standard output and error are returned in
//! [`TagOutput`], and the exit codes of the C++ `exit()` calls are its
//! `exit_code`.

use chrome_updater_6::tag::DEFAULT_BINARY_TAG_BYTES;
use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;

/// `kSetTagSwitch`.
pub const SET_TAG_SWITCH: &str = "set-tag";
/// `kPaddedLength`.
pub const PADDED_LENGTH: &str = "padded-length";
/// `kGetTagSwitch`.
pub const GET_TAG_SWITCH: &str = "get-tag";
/// `kOutFilenameSwitch`.
pub const OUT_FILENAME_SWITCH: &str = "out";

/// The file operations of `chrome/updater/tag.h` that `TagMain` calls.
pub trait TagFileOps {
    /// `tagging::BinaryReadTagString(file)`: the tag of `file`, or an empty
    /// string when there is none or the read fails.
    fn binary_read_tag_string(&self, file: &str) -> Vec<u8>;

    /// `tagging::BinaryWriteTag(in_file, tag_string, padded_length, out_file)`.
    /// Returns whether the tag was written.
    fn binary_write_tag(
        &self,
        in_file: &str,
        tag_string: &[u8],
        padded_length: usize,
        out_file: &str,
    ) -> bool;
}

/// `CommandLineArguments`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandLineArguments {
    /// Whether to print the current tag string.
    pub get_tag_string: bool,
    /// Whether to write a tag within the binary.
    pub set_superfluous_cert: bool,
    /// The tag string to validate and set within the binary.
    pub tag_string: Vec<u8>,
    /// The minimum size in bytes to which the injected tag space is padded.
    pub padded_length: Option<i32>,
    /// The input file, which may be the output file.
    pub in_filename: String,
    /// The output file. Empty means that the binary is updated in place.
    pub out_filename: String,
}

/// What the process writes and returns. `stdout` and `stderr` are bytes,
/// since a tag is not always UTF-8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagOutput {
    /// What `std::cout` gets.
    pub stdout: Vec<u8>,
    /// What `std::cerr` gets.
    pub stderr: Vec<u8>,
    /// The value that `main` returns, or the argument of `exit()`.
    pub exit_code: i32,
}

/// `PrintUsageAndExit`. The C++ calls `exit(255)`.
pub fn print_usage_and_exit(cmdline: &CommandLine) -> TagOutput {
    let usage = format!(
        "Usage: {} [--get-tag|set-tag[=TAG]] [--padded-length=PADDED_LENGTH] \
         [--out=OUT] binary.[exe|msi|pkg]\n",
        cmdline.program
    );
    TagOutput {
        stderr: usage.into_bytes(),
        exit_code: 255,
        ..TagOutput::default()
    }
}

/// `HandleError`. The C++ calls `exit(1)`.
pub fn handle_error(error: i32) -> TagOutput {
    TagOutput {
        stderr: format!("Error: {error}\n").into_bytes(),
        exit_code: 1,
        ..TagOutput::default()
    }
}

/// `ParseCommandLineArgs`. Returns the usage output when the arguments are
/// not valid. The C++ calls `base::CommandLine::Init`, which the caller does
/// here by passing `argv`, with the program name first.
pub fn parse_command_line_args(argv: &[&str]) -> Result<CommandLineArguments, TagOutput> {
    let mut args = CommandLineArguments::default();
    let mut cmdline = CommandLine::from_argv(argv.iter().copied());
    if argv.len() == 1 || cmdline.args().len() != 1 {
        return Err(print_usage_and_exit(&cmdline));
    }
    let Some(in_filename) = cmdline.args().first() else {
        return Err(print_usage_and_exit(&cmdline));
    };
    args.in_filename = in_filename.clone();

    args.out_filename = cmdline.switch_value(OUT_FILENAME_SWITCH).to_owned();
    cmdline.remove_switch(OUT_FILENAME_SWITCH);

    args.get_tag_string = cmdline.has_switch(GET_TAG_SWITCH);
    cmdline.remove_switch(GET_TAG_SWITCH);

    args.set_superfluous_cert = cmdline.has_switch(SET_TAG_SWITCH);
    args.tag_string = cmdline.switch_value(SET_TAG_SWITCH).as_bytes().to_vec();
    cmdline.remove_switch(SET_TAG_SWITCH);

    if cmdline.has_switch(PADDED_LENGTH) {
        let padded_length =
            string_to_int::<i32>(cmdline.switch_value(PADDED_LENGTH)).filter(|length| *length >= 0);
        let Some(padded_length) = padded_length else {
            return Err(print_usage_and_exit(&cmdline));
        };
        args.padded_length = Some(padded_length);
        cmdline.remove_switch(PADDED_LENGTH);
    }

    if let Some((name, _)) = cmdline.switches().iter().next() {
        let mut output = print_usage_and_exit(&cmdline);
        let mut stderr = format!("Unexpected command line switch: {name}\n").into_bytes();
        stderr.append(&mut output.stderr);
        output.stderr = stderr;
        return Err(output);
    }

    Ok(args)
}

/// `TagMain`: reads the tag when asked, then writes the tag when asked.
pub fn tag_main(argv: &[&str], ops: &dyn TagFileOps) -> TagOutput {
    let args = match parse_command_line_args(argv) {
        Ok(args) => args,
        Err(output) => return output,
    };
    let mut output = TagOutput::default();

    if args.get_tag_string {
        let tag_string = ops.binary_read_tag_string(&args.in_filename);
        if tag_string.is_empty() {
            return TagOutput {
                stdout: b"Could not get tag string, see log for details\n".to_vec(),
                exit_code: 1,
                ..output
            };
        }
        output.stdout.extend_from_slice(&tag_string);
        output.stdout.push(b'\n');
    }

    if args.set_superfluous_cert {
        let padded_length = match args.padded_length {
            Some(length) => usize::try_from(length).unwrap_or(0),
            None => DEFAULT_BINARY_TAG_BYTES,
        };
        let out_file = if args.out_filename.is_empty() {
            &args.in_filename
        } else {
            &args.out_filename
        };
        if !ops.binary_write_tag(&args.in_filename, &args.tag_string, padded_length, out_file) {
            return TagOutput {
                stdout: b"Could not write tag, see log for details\n".to_vec(),
                exit_code: 1,
                ..output
            };
        }
    }

    output
}

/// `main`: the exit code of `tag_main`. The caller ends the process with it.
pub fn main_entry(argv: &[&str], ops: &dyn TagFileOps) -> i32 {
    tag_main(argv, ops).exit_code
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// One call of `binary_write_tag`: in file, tag, padded length, out file.
    type Write = (String, Vec<u8>, usize, String);

    /// A file that has `tag` in it. Writes are recorded.
    struct FakeFiles {
        tag: Vec<u8>,
        writes: RefCell<Vec<Write>>,
        write_ok: bool,
    }

    impl TagFileOps for FakeFiles {
        fn binary_read_tag_string(&self, _file: &str) -> Vec<u8> {
            self.tag.clone()
        }

        fn binary_write_tag(
            &self,
            in_file: &str,
            tag_string: &[u8],
            padded_length: usize,
            out_file: &str,
        ) -> bool {
            self.writes.borrow_mut().push((
                in_file.to_owned(),
                tag_string.to_vec(),
                padded_length,
                out_file.to_owned(),
            ));
            self.write_ok
        }
    }

    fn files(tag: &str, write_ok: bool) -> FakeFiles {
        FakeFiles {
            tag: tag.as_bytes().to_vec(),
            writes: RefCell::new(Vec::new()),
            write_ok,
        }
    }

    #[test]
    fn no_arguments_prints_usage_and_exits_255() {
        let output = tag_main(&["tag"], &files("", true));
        assert_eq!(output.exit_code, 255);
        assert_eq!(
            output.stderr,
            b"Usage: tag [--get-tag|set-tag[=TAG]] [--padded-length=PADDED_LENGTH] \
              [--out=OUT] binary.[exe|msi|pkg]\n"
                .to_vec()
        );
        assert!(output.stdout.is_empty());
    }

    #[test]
    fn unexpected_switch_is_named_first() {
        let output = tag_main(&["tag", "--zz", "--aa", "bin.exe"], &files("", true));
        assert_eq!(output.exit_code, 255);
        assert!(output
            .stderr
            .starts_with(b"Unexpected command line switch: aa\n"));
    }

    #[test]
    fn get_tag_prints_the_tag() {
        let output = tag_main(&["tag", "--get-tag", "bin.exe"], &files("ab=c", true));
        assert_eq!(output.exit_code, 0);
        assert_eq!(output.stdout, b"ab=c\n".to_vec());
    }

    #[test]
    fn get_tag_without_a_tag_fails() {
        let output = tag_main(&["tag", "--get-tag", "bin.exe"], &files("", true));
        assert_eq!(output.exit_code, 1);
        assert_eq!(
            output.stdout,
            b"Could not get tag string, see log for details\n".to_vec()
        );
    }

    #[test]
    fn set_tag_writes_in_place_with_default_padding() {
        let fake = files("", true);
        let output = tag_main(&["tag", "--set-tag=x=y", "bin.exe"], &fake);
        assert_eq!(output.exit_code, 0);
        assert_eq!(
            fake.writes.borrow().as_slice(),
            [(
                "bin.exe".to_owned(),
                b"x=y".to_vec(),
                DEFAULT_BINARY_TAG_BYTES,
                "bin.exe".to_owned()
            )]
        );
    }

    #[test]
    fn set_tag_uses_padded_length_and_out_file() {
        let fake = files("", true);
        let output = tag_main(
            &[
                "tag",
                "--set-tag=t",
                "--padded-length=0",
                "--out=o.exe",
                "bin.exe",
            ],
            &fake,
        );
        assert_eq!(output.exit_code, 0);
        assert_eq!(
            fake.writes.borrow().as_slice(),
            [("bin.exe".to_owned(), b"t".to_vec(), 0, "o.exe".to_owned())]
        );
    }

    #[test]
    fn negative_padded_length_is_usage() {
        let output = tag_main(
            &["tag", "--set-tag", "--padded-length=-1", "bin.exe"],
            &files("", true),
        );
        assert_eq!(output.exit_code, 255);
    }

    #[test]
    fn failed_write_prints_message_and_exits_1() {
        let output = tag_main(&["tag", "--set-tag=t", "bin.exe"], &files("", false));
        assert_eq!(output.exit_code, 1);
        assert_eq!(
            output.stdout,
            b"Could not write tag, see log for details\n".to_vec()
        );
    }

    #[test]
    fn handle_error_exits_1_with_the_code() {
        let output = handle_error(7);
        assert_eq!(output.exit_code, 1);
        assert_eq!(output.stderr, b"Error: 7\n".to_vec());
    }
}
