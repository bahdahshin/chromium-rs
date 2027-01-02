// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/borealis/borealis_hardware_checker.{h,cc}`.
//!
//! The C++ reads the board name, the CPU brand, the memory and a feature flag
//! in the check, which runs on a thread pool. Here those values are read into
//! a [`HardwareSnapshot`] on the calling thread, and the check runs on a
//! background thread. Its result is posted back to the task queue of the
//! caller, with the [`RemotePoster`] of that queue.
//!
//! The RE2 patterns of the C++ are written out by hand.

use std::cell::RefCell;

use chromium_base::task::RemotePoster;

/// One gibibyte, `kGibi` of the C++.
const GIBI: u64 = 1024 * 1024 * 1024;

thread_local! {
    /// `g_cpu_brand_for_test_`: the CPU brand that `set_cpu_for_testing` set on
    /// this thread, if any.
    static CPU_BRAND_FOR_TEST: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The machine values that the check reads.
pub trait HardwareEnvironment {
    /// `base::SysInfo::GetLsbReleaseBoard()`.
    fn lsb_release_board(&self) -> String;
    /// `base::CPU::GetInstanceNoAllocation().cpu_brand()`.
    fn cpu_brand(&self) -> String;
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`, in bytes.
    fn total_physical_memory_bytes(&self) -> u64;
    /// `base::FeatureList::IsEnabled(ash::features::kFeatureManagementBorealis)`.
    fn feature_management_borealis_enabled(&self) -> bool;
}

/// The values of a machine that the check needs, which can be sent to the
/// background thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardwareSnapshot {
    lsb_release_board: String,
    cpu_brand: String,
    total_physical_memory_bytes: u64,
    feature_management_borealis_enabled: bool,
}

/// `SetCpuForTesting`: makes the check use `cpu_brand` on this thread, or the
/// CPU of the machine again for `None`.
pub fn set_cpu_for_testing(cpu_brand: Option<String>) {
    CPU_BRAND_FOR_TEST.with(|cpu| *cpu.borrow_mut() = cpu_brand);
}

/// Reads the values of `environment` that the check needs. The CPU brand set by
/// [`set_cpu_for_testing`] on this thread takes the place of the machine's.
#[must_use]
pub fn read_hardware_snapshot(environment: &dyn HardwareEnvironment) -> HardwareSnapshot {
    let cpu_brand = CPU_BRAND_FOR_TEST
        .with(|cpu| cpu.borrow().clone())
        .unwrap_or_else(|| environment.cpu_brand());
    HardwareSnapshot {
        lsb_release_board: environment.lsb_release_board(),
        cpu_brand,
        total_physical_memory_bytes: environment.total_physical_memory_bytes(),
        feature_management_borealis_enabled: environment.feature_management_borealis_enabled(),
    }
}

/// `HasSufficientHardware`: runs the check on a background thread, and posts
/// `callback` with its result to the queue of `poster`.
pub fn has_sufficient_hardware(
    snapshot: HardwareSnapshot,
    poster: RemotePoster,
    callback: Box<dyn FnOnce(bool) + Send>,
) {
    std::thread::spawn(move || {
        let result = check(&snapshot);
        poster.post(move || callback(result));
    });
}

/// `GetBoardName`: the board, with the suffix after the first dash removed,
/// unless the suffix is `borealis`.
///
/// # Panics
///
/// Panics (CHECK) if the board name is empty.
fn get_board_name(board: &str) -> String {
    let pieces: Vec<&str> = if board.is_empty() {
        Vec::new()
    } else {
        board.split('-').collect()
    };
    if pieces.len() >= 2 && pieces[1] == "borealis" {
        return format!("{}-{}", pieces[0], pieces[1]);
    }
    assert!(!pieces.is_empty(), "the board name is empty");
    pieces[0].to_string()
}

/// `IsBoard`.
fn is_board(snapshot: &HardwareSnapshot, board: &str) -> bool {
    get_board_name(&snapshot.lsb_release_board) == board
}

/// `BoardIn`.
fn board_in(snapshot: &HardwareSnapshot, boards: &[&str]) -> bool {
    let name = get_board_name(&snapshot.lsb_release_board);
    boards.contains(&name.as_str())
}

/// `RE2::PartialMatch(cpu, "((i[357]-)|(Core.* [357]))")`: an `i3-`, `i5-` or
/// `i7-` model, or `Core`, then anything but a newline, then a space and a
/// digit 3, 5 or 7.
fn matches_intel_cpu(cpu: &str) -> bool {
    if ["i3-", "i5-", "i7-"]
        .iter()
        .any(|model| cpu.contains(model))
    {
        return true;
    }
    cpu.match_indices("Core").any(|(position, _)| {
        let rest = &cpu.as_bytes()[position + 4..];
        (0..rest.len().saturating_sub(1)).any(|index| {
            rest[index] == b' '
                && matches!(rest[index + 1], b'3' | b'5' | b'7')
                && !rest[..index].contains(&b'\n')
        })
    })
}

/// `RE2::PartialMatch(cpu, "Ryzen [357]")`.
fn matches_amd_cpu(cpu: &str) -> bool {
    ["Ryzen 3", "Ryzen 5", "Ryzen 7"]
        .iter()
        .any(|model| cpu.contains(model))
}

/// The CPU patterns that `Check` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CpuRegex {
    /// `kIntelCpuRegex`.
    Intel,
    /// `kAmdCpuRegex`.
    Amd,
    /// `".*"`, which matches any CPU.
    Any,
}

/// `CpuRegexMatches`: whether the CPU brand matches `cpu_regex`.
fn cpu_regex_matches(cpu: &str, cpu_regex: CpuRegex) -> bool {
    match cpu_regex {
        CpuRegex::Intel => matches_intel_cpu(cpu),
        CpuRegex::Amd => matches_amd_cpu(cpu),
        CpuRegex::Any => true,
    }
}

/// `HasMemory`: whether `total_bytes` is at least `mem_bytes`.
fn has_memory(total_bytes: u64, mem_bytes: u64) -> bool {
    total_bytes >= mem_bytes
}

/// `HasSufficientHardware(cpu_regex)`: 7 GiB of memory and a CPU that matches.
fn has_sufficient_hardware_with(snapshot: &HardwareSnapshot, cpu_regex: CpuRegex) -> bool {
    has_memory(snapshot.total_physical_memory_bytes, 7 * GIBI)
        && cpu_regex_matches(&snapshot.cpu_brand, cpu_regex)
}

/// `InTargetSegment`.
fn in_target_segment(snapshot: &HardwareSnapshot) -> bool {
    snapshot.feature_management_borealis_enabled
}

/// `Check`: whether the machine has the hardware for Borealis.
fn check(snapshot: &HardwareSnapshot) -> bool {
    let intel = || has_sufficient_hardware_with(snapshot, CpuRegex::Intel);
    let amd = || has_sufficient_hardware_with(snapshot, CpuRegex::Amd);
    if board_in(snapshot, &["hatch", "drallion", "puff"]) {
        return intel();
    }
    if is_board(snapshot, "volteer") {
        return intel();
    }
    if board_in(snapshot, &["brya", "adlrvp", "brask", "brox"]) {
        return intel();
    }
    if board_in(snapshot, &["guybrush", "majolica"]) {
        return amd();
    }
    if board_in(snapshot, &["aurora", "myst"]) {
        return true;
    }
    if is_board(snapshot, "nissa") {
        return intel() && in_target_segment(snapshot);
    }
    if is_board(snapshot, "skyrim") {
        return amd() && in_target_segment(snapshot);
    }
    if is_board(snapshot, "rex") {
        // The pattern ".*" matches any CPU. The correct CPU pattern of this
        // board is not known yet, so any CPU is accepted.
        return has_sufficient_hardware_with(snapshot, CpuRegex::Any);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use std::sync::mpsc;
    use std::time::Duration;

    fn snapshot(board: &str, cpu: &str, memory_gib: u64, feature: bool) -> HardwareSnapshot {
        HardwareSnapshot {
            lsb_release_board: board.to_string(),
            cpu_brand: cpu.to_string(),
            total_physical_memory_bytes: memory_gib * GIBI,
            feature_management_borealis_enabled: feature,
        }
    }

    /// Runs the check on the same values that the C++ test uses.
    fn check_case(board: &str, cpu: &str, memory_gib: u64) -> bool {
        check(&snapshot(board, cpu, memory_gib, false))
    }

    #[test]
    fn hatch() {
        // Valid case, we don't care about model.
        assert!(check_case("hatch", "Intel(R) Core(TM) i3-10110U CPU", 8));
        // Insufficient ram
        assert!(!check_case("hatch", "Intel(R) Core(TM) i3-10110U CPU", 6));
        // Insufficient CPU
        assert!(!check_case("hatch", "Intel(R) Celeron(R) CPU 5205U", 8));
    }

    #[test]
    fn volteer() {
        // Previous CPU name branding
        assert!(check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) i5-1145G7 @ 2.60GHz",
            8
        ));
        assert!(check_case(
            "volteer-foo",
            "11th Gen Intel(R) Core(TM) i5-1145G7 @ 2.60GHz",
            8
        ));
        // New CPU name branding
        assert!(check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) 5 NOT_A_CPU",
            8
        ));
        // Insufficient ram/cpu - previous CPU name branding
        assert!(!check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) i5-1145G7 @ 2.60GHz",
            2
        ));
        assert!(!check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) i1-1145G7 @ 2.60GHz",
            8
        ));
        // Insufficient ram/cpu - new CPU name branding
        assert!(!check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) 1 NOT_A_CPU",
            8
        ));
        assert!(!check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) 5 NOT_A_CPU",
            2
        ));
    }

    #[test]
    fn volteer_with_any_model() {
        // The C++ test also sets a model in the statistics provider. The check
        // does not read the model, so only the board, CPU and memory are given.
        assert!(check_case(
            "volteer",
            "11th Gen Intel(R) Core(TM) i5-1145G7 @ 2.60GHz",
            8
        ));
    }

    #[test]
    fn guybrush_majolica() {
        assert!(check_case(
            "guybrush",
            "AMD Ryzen 5 5625C with Radeon Graphics",
            8
        ));
        assert!(check_case(
            "majolica",
            "AMD Ryzen 5 5625C with Radeon Graphics",
            8
        ));
        assert!(check_case(
            "guybrush-dash",
            "AMD Ryzen 5 5625C with Radeon Graphics",
            8
        ));
        assert!(!check_case(
            "majolica",
            "AMD Ryzen 5 5625C with Radeon Graphics",
            1
        ));
    }

    #[test]
    fn aurora() {
        assert!(check(&snapshot("aurora", "", 0, false)));
    }

    #[test]
    fn myst() {
        assert!(check(&snapshot("myst", "", 0, false)));
    }

    #[test]
    fn nissa() {
        // Nissa without FeatureManagement's flag are disallowed.
        assert!(!check(&snapshot(
            "nissa",
            "Intel(R) Core(TM) i3-X105",
            8,
            false
        )));
        // With FeatureManagement's flag, they are allowed.
        assert!(check(&snapshot(
            "nissa",
            "Intel(R) Core(TM) i3-X105",
            8,
            true
        )));
    }

    #[test]
    fn skyrim() {
        let cpu = "AMD Ryzen 5 X303 with Radeon Graphics";
        assert!(!check(&snapshot("skyrim", cpu, 8, false)));
        assert!(check(&snapshot("skyrim", cpu, 8, true)));
    }

    #[test]
    fn rex() {
        assert!(check_case("rex", "Fake Cpu", 8));
        assert!(!check_case("rex", "Fake Cpu", 4));
    }

    #[test]
    fn board_name_keeps_borealis_suffix() {
        assert_eq!(
            get_board_name("volteer-borealis-signed"),
            "volteer-borealis"
        );
        assert_eq!(get_board_name("volteer-kernelnext"), "volteer");
    }

    #[test]
    #[should_panic(expected = "the board name is empty")]
    fn empty_board_name_panics() {
        let _ = get_board_name("");
    }

    #[test]
    fn result_is_posted_to_the_queue() {
        let queue = TaskQueue::default();
        let (sender, receiver) = mpsc::channel();
        has_sufficient_hardware(
            snapshot("rex", "Fake Cpu", 8, false),
            queue.remote_poster(),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        );
        assert!(queue.run_until_remote_task(Duration::from_secs(10)));
        assert_eq!(receiver.try_recv(), Ok(true));
    }
}
