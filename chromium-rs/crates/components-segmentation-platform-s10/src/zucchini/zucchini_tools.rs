// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/zucchini_tools.cc`.

use std::io::Write;
use std::rc::Rc;

use chrome_installer_s2::disassembler::Disassembler;
use chrome_installer_s2::io_utils::{as_hex_u64, PrefixSep};
use components_optimization_guide_s13::ensemble_matcher::EnsembleMatcher;
use components_optimization_guide_s13::heuristic_ensemble_matcher::HeuristicEnsembleMatcher;
use components_segmentation_platform_s2::zucchini::version_info::{MAJOR_VERSION, MINOR_VERSION};
use components_signin_s1::buffer_view::ConstBufferView;
use components_signin_s1::image_utils::{cast_executable_type_to_string, is_image_size_valid};
use components_update_client_s3::imposed_ensemble_matcher::ImposedEnsembleMatcher;
use components_zucchini_s1::element_detection::{
    detect_element_from_disassembler, get_supported_disassemblers, make_disassembler_of_type,
    make_disassembler_without_fallback, Disassemblers, ElementFinder,
};
use components_zucchini_s2::zucchini::{status, GenerateOptions};

/// `PrintInfo`: writes the version and the supported architectures.
pub fn print_info(out: &mut dyn Write, disassemblers: Rc<dyn Disassemblers>) {
    let _ = writeln!(out, "Version: {MAJOR_VERSION}.{MINOR_VERSION}");
    let _ = writeln!(out, "Supported architectures:");

    let supported = get_supported_disassemblers(&*disassemblers);
    let max_name_len = supported
        .iter()
        .map(|info| info.name.len())
        .max()
        .unwrap_or(0);

    // Each architecture currently supports a single version, so default, gen,
    // and apply print the same value; separate columns are kept for upcoming
    // multi-version disassembler support.
    for info in &supported {
        let type_bytes = cast_executable_type_to_string(info.exe_type);
        let type_name = String::from_utf8_lossy(&type_bytes);
        let padding = " ".repeat(max_name_len - info.name.len() + 2);
        let version = info.version;
        let _ = writeln!(
            out,
            "  {type_name}  {name}{padding}default={version}  gen=[{version}]  apply=[{version}]",
            name = info.name,
        );
    }
}

/// `ReadReferences`: writes the reference groups of the executable in `image`,
/// and the references themselves when `do_dump` is set.
pub fn read_references(
    image: ConstBufferView<'_>,
    do_dump: bool,
    out: &mut dyn Write,
    disassemblers: Rc<dyn Disassemblers>,
) -> status::Code {
    if !is_image_size_valid(image.size() as u64, "image") {
        return status::Code::InvalidOldImage;
    }

    let Some(disasm) = make_disassembler_without_fallback(&*disassemblers, image) else {
        let _ = writeln!(out, "Input file not recognized as executable.");
        return status::Code::InvalidOldImage;
    };

    for group in disasm.make_reference_groups() {
        let mut targets: Vec<u32> = Vec::new();
        let mut refs = group.get_reader(&*disasm);
        while let Some(reference) = refs.get_next() {
            targets.push(reference.target);
        }
        let num_locations = targets.len();
        targets.sort_unstable();
        targets.dedup();
        let num_targets = targets.len();

        let _ = write!(
            out,
            "Type {}: Pool={}, width={}, #locations={num_locations}, #targets={num_targets}",
            group.type_tag().value(),
            group.pool_tag().value(),
            group.width(),
        );
        if num_targets > 0 {
            let ratio = num_locations as f64 / num_targets as f64;
            let _ = write!(out, " (ratio={ratio:.4})");
        }
        let _ = writeln!(out);

        if do_dump {
            let mut refs = group.get_reader(&*disasm);
            while let Some(reference) = refs.get_next() {
                let _ = writeln!(
                    out,
                    "  {} {}",
                    as_hex_u64(reference.location as u64, 8),
                    as_hex_u64(reference.target as u64, 8),
                );
            }
        }
    }

    status::Code::Success
}

/// `DetectAll`: writes the executables that are found in `image`, and returns
/// them in `sub_image_list`. The list is cleared first.
pub fn detect_all<'a>(
    image: ConstBufferView<'a>,
    options: &GenerateOptions,
    out: &mut dyn Write,
    sub_image_list: &mut Vec<ConstBufferView<'a>>,
    disassemblers: Rc<dyn Disassemblers>,
) -> status::Code {
    sub_image_list.clear();
    if !is_image_size_valid(image.size() as u64, "image") {
        return status::Code::InvalidOldImage;
    }

    let size = image.size();
    let mut last_out_pos = 0usize;
    let mut total_bytes_found = 0usize;

    let print_range = |out: &mut dyn Write, pos: usize, size: usize, msg: &str| {
        let _ = writeln!(
            out,
            "-- {} +{}: {msg}",
            as_hex_u64(pos as u64, 8),
            as_hex_u64(size as u64, 8),
        );
    };

    let detector_disassemblers = Rc::clone(&disassemblers);
    let mut element_finder = ElementFinder::new(
        image,
        Box::new(move |view| detect_element_from_disassembler(&*detector_disassemblers, view)),
        options.start_scan_at,
    );
    while let Some(element) = element_finder.get_next() {
        let sub_image = image.sub_view(element.region());
        sub_image_list.push(sub_image);
        let pos = element.offset;
        let prog_size = sub_image.size();
        if last_out_pos < pos {
            print_range(out, last_out_pos, pos - last_out_pos, "?");
        }
        // The element was found by the same disassemblers, so the type text is
        // empty if the disassembler cannot be made again.
        let type_text = make_disassembler_of_type(&*disassemblers, sub_image, element.exe_type)
            .map(|disasm: Box<dyn Disassembler<'_> + '_>| disasm.exe_type_string())
            .unwrap_or_default();
        print_range(out, pos, prog_size, &type_text);
        total_bytes_found += prog_size;
        last_out_pos = pos + prog_size;
    }
    if last_out_pos < size {
        print_range(out, last_out_pos, size - last_out_pos, "?");
    }
    let _ = writeln!(out);

    // Print summary, using decimal instead of hexadecimal.
    let _ = write!(out, "Detected {total_bytes_found}/{size} bytes => ");
    let percent = total_bytes_found as f64 * 100.0 / size as f64;
    // C printf prints NaN as "-nan" on Linux x86, which is what an empty image
    // gives.
    if percent.is_nan() {
        let _ = writeln!(out, "-nan%.");
    } else {
        let _ = writeln!(out, "{percent:.2}%.");
    }

    status::Code::Success
}

/// `MatchAll`: writes the matches of `old_image` and `new_image`, and the
/// command line option that imposes them.
pub fn match_all(
    old_image: ConstBufferView<'_>,
    new_image: ConstBufferView<'_>,
    options: &GenerateOptions,
    out: &mut dyn Write,
    disassemblers: Rc<dyn Disassemblers>,
) -> status::Code {
    if !is_image_size_valid(old_image.size() as u64, "old_image") {
        return status::Code::InvalidOldImage;
    }
    if !is_image_size_valid(new_image.size() as u64, "new_image") {
        return status::Code::InvalidNewImage;
    }

    let run_ok;
    let matches_text;
    let num_matches;
    let num_identical;
    if options.imposed_matches.is_empty() {
        let mut matcher = HeuristicEnsembleMatcher::new(
            options.start_scan_at,
            Some(&mut *out),
            Rc::clone(&disassemblers),
        );
        run_ok = matcher.run_match(old_image, new_image);
        matches_text = matcher.matches().to_vec();
        num_matches = matches_text.len();
        num_identical = matcher.num_identical();
    } else {
        if options.start_scan_at > 0 {
            eprintln!("-start_scan_at option is meaningless under -imposed.");
        }
        let mut matcher = ImposedEnsembleMatcher::new(
            options.imposed_matches.clone().into_bytes(),
            &*disassemblers,
        );
        run_ok = matcher.run_match(old_image, new_image);
        matches_text = matcher.matches().to_vec();
        num_matches = matches_text.len();
        num_identical = matcher.num_identical();
    }
    if !run_ok {
        let _ = write!(out, "RunMatch() failed.");
        return status::Code::Fatal;
    }
    let _ = write!(
        out,
        "Found {num_matches} nontrivial matches and {num_identical} identical matches.\n\
         To impose the same matches by command line, use: \n  -impose="
    );
    let mut sep = PrefixSep::new(",");
    for element_match in &matches_text {
        let _ = write!(out, "{}{}", sep.next_prefix(), element_match);
    }
    let _ = writeln!(out);

    status::Code::Success
}

#[cfg(test)]
mod tests {
    use components_signin_s1::image_utils::ExecutableType;
    use components_zucchini_s1::element_detection::DisassemblerVersionInfo;

    use super::*;

    /// The disassemblers of a build with ELF enabled: the no-op entry and the
    /// ELF AArch64 entry, both at version 1. The names are the C++ names of
    /// `GetSupportedDisassemblers()`: `"No-op (raw)"` and
    /// `ElfAArch64Traits::kExeTypeString`, which is `"ELF ARM64"`.
    struct FixedDisassemblers;

    impl Disassemblers for FixedDisassemblers {
        fn supported(&self) -> Vec<DisassemblerVersionInfo> {
            vec![
                DisassemblerVersionInfo {
                    exe_type: ExecutableType::NoOp,
                    name: "No-op (raw)",
                    version: 1,
                },
                DisassemblerVersionInfo {
                    exe_type: ExecutableType::ElfAArch64,
                    name: "ELF ARM64",
                    version: 1,
                },
            ]
        }

        // The print needs no disassembler: nothing is detected or made.
        fn quick_detect(&self, _exe_type: ExecutableType, _image: ConstBufferView<'_>) -> bool {
            false
        }

        fn make<'a>(
            &self,
            _exe_type: ExecutableType,
            _image: ConstBufferView<'a>,
        ) -> Option<Box<dyn Disassembler<'a> + 'a>> {
            None
        }
    }

    #[test]
    fn print_info_lists_the_supported_architectures() {
        let disassemblers: Rc<dyn Disassemblers> = Rc::new(FixedDisassemblers);
        let mut out: Vec<u8> = Vec::new();
        print_info(&mut out, disassemblers.clone());
        let output = String::from_utf8(out).expect("the output is text");
        assert!(!output.is_empty());
        assert!(output.ends_with('\n'));
        let lines: Vec<&str> = output[..output.len() - 1].split('\n').collect();

        let supported = get_supported_disassemblers(&*disassemblers);
        assert_eq!(lines.len(), supported.len() + 2);
        assert_eq!(
            lines[0],
            format!("Version: {MAJOR_VERSION}.{MINOR_VERSION}")
        );
        assert_eq!(lines[1], "Supported architectures:");

        let mut default_col: Option<usize> = None;
        let mut min_padding = usize::MAX;
        let mut saw_noop = false;
        let mut saw_ea64 = false;
        for (i, info) in supported.iter().enumerate() {
            let line = lines[i + 2];
            let type_name = String::from_utf8_lossy(&cast_executable_type_to_string(info.exe_type))
                .into_owned();
            let prefix = format!("  {type_name}  {}", info.name);
            assert!(line.starts_with(&prefix), "{line:?} starts with {prefix:?}");

            // The "default=" column is aligned across all lines, with
            // space-only padding and two spaces at least after the longest
            // name.
            let col = line.find("default=").expect("the line has default=");
            assert!(col >= prefix.len() + 2);
            let padding = col - prefix.len();
            assert_eq!(&line[prefix.len()..col], " ".repeat(padding));
            min_padding = min_padding.min(padding);
            match default_col {
                None => default_col = Some(col),
                Some(expected) => assert_eq!(col, expected),
            }

            if info.exe_type == ExecutableType::NoOp {
                saw_noop = true;
                assert_eq!(&line[col..], "default=1  gen=[1]  apply=[1]");
            } else if info.exe_type == ExecutableType::ElfAArch64 {
                saw_ea64 = true;
                assert_eq!(&line[col..], "default=1  gen=[1]  apply=[1]");
            }
        }
        assert_eq!(min_padding, 2);
        assert!(saw_noop);
        assert!(saw_ea64);
    }
}
