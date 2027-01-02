// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/perf/cpu_identity.{h,cc}`.
//!
//! `GetCPUIdentity()` reads the operating system and the CPU. That is not
//! available to this crate, so the caller passes a [`CpuInfo`].

/// `metrics::CPUIdentity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CpuIdentity {
    /// The system architecture based on uname(). (Not a property of the CPU.)
    pub arch: String,
    /// The kernel release version.
    pub release: String,
    /// CUID fields: the vendor, e.g. "GenuineIntel".
    pub vendor: String,
    pub family: i32,
    pub model: i32,
    /// CPU model name, e.g. "Intel(R) Celeron(R) 2955U @ 1.40GHz".
    pub model_name: String,
}

/// The values that `GetCPUIdentity()` reads from the system.
pub trait CpuInfo {
    /// `base::SysInfo::OperatingSystemArchitecture()`.
    fn operating_system_architecture(&self) -> String;
    /// `base::SysInfo::KernelVersion()`, used on ChromeOS.
    fn kernel_version(&self) -> String;
    /// `base::SysInfo::OperatingSystemVersion()`, used on Linux.
    fn operating_system_version(&self) -> String;
    /// `base::CPU::vendor_name()`.
    fn cpu_vendor_name(&self) -> String;
    /// `base::CPU::family()`.
    fn cpu_family(&self) -> i32;
    /// `base::CPU::model()`.
    fn cpu_model(&self) -> i32;
    /// `base::CPU::cpu_brand()`.
    fn cpu_brand(&self) -> String;
}

/// `GetCPUIdentity()`. `is_chromeos` selects the release string: the kernel
/// version on ChromeOS, and the operating system version on Linux.
pub fn get_cpu_identity(info: &dyn CpuInfo, is_chromeos: bool) -> CpuIdentity {
    let release = if is_chromeos {
        info.kernel_version()
    } else {
        info.operating_system_version()
    };
    CpuIdentity {
        arch: info.operating_system_architecture(),
        release,
        vendor: info.cpu_vendor_name(),
        family: info.cpu_family(),
        model: info.cpu_model(),
        model_name: info.cpu_brand(),
    }
}

/// `internal::kCpuUarchTable`, sorted by the family and model key.
/// Source: http://instlatx64.atw.hu/ for CPUID to model name, and
/// http://www.cpu-world.com for model name to microarchitecture.
pub const CPU_UARCH_TABLE: &[(&str, &str)] = &[
    ("06_09", "Banias"),
    ("06_0D", "Dothan"),
    ("06_0F", "Merom"),
    ("06_16", "Merom"),
    ("06_17", "Nehalem"),
    ("06_1A", "Nehalem"),
    ("06_1C", "Bonnell"), // Atom
    ("06_1D", "Nehalem"),
    ("06_1E", "Nehalem"),
    ("06_1F", "Nehalem"),
    ("06_25", "Westmere"),
    ("06_26", "Bonnell"), // Atom
    ("06_2A", "SandyBridge"),
    ("06_2C", "Westmere"),
    ("06_2D", "SandyBridge"),
    ("06_2E", "Nehalem"),
    ("06_2F", "Westmere"),
    ("06_36", "Saltwell"), // Atom
    ("06_37", "Silvermont"),
    ("06_3A", "IvyBridge"),
    ("06_3C", "Haswell"),
    ("06_3D", "Broadwell"),
    ("06_3E", "IvyBridge"),
    ("06_3F", "Haswell"),
    ("06_45", "Haswell"),
    ("06_46", "Haswell"),
    ("06_47", "Broadwell"),  // Broadwell-H
    ("06_4C", "Airmont"),    // Braswell
    ("06_4D", "Silvermont"), // Avoton/Rangely
    ("06_4E", "Skylake"),
    ("06_55", "Skylake"),   // Skylake-X
    ("06_56", "Broadwell"), // Broadwell-DE
    ("06_5C", "Goldmont"),
    ("06_5E", "Skylake"),
    ("06_5F", "Goldmont"), // Denverton
    ("06_66", "CannonLake"),
    ("06_7A", "GoldmontPlus"),
    ("06_7E", "IceLake"),
    ("06_8C", "Tigerlake"),
    ("06_8D", "Tigerlake"),
    ("06_8E", "Kabylake"),
    ("06_96", "Tremont"), // Elkhart Lake
    ("06_97", "AlderLake"),
    ("06_9A", "AlderLake"),
    ("06_9C", "Tremont"), // Jasperlake
    ("06_9E", "Kabylake"),
    ("06_A5", "CometLake"),
    ("06_A6", "CometLake"),
    ("06_A7", "RocketLake"),
    ("06_B7", "RaptorLake"),
    ("06_BA", "RaptorLake"),
    ("06_BE", "Gracemont"), // Alderlake-N
    ("06_BF", "RaptorLake"),
    ("0F_03", "Prescott"),
    ("0F_04", "Prescott"),
    ("0F_06", "Presler"),
    ("0F_68", "Athlon64"),
    ("0F_6B", "Athlon64"),
    ("10_02", "K10"),
    ("10_04", "K10"),
    ("10_05", "K10"),
    ("10_06", "K10"),
    ("10_0A", "K10"),
    ("12_01", "Llano"),
    ("14_01", "Bobcat"),
    ("14_02", "Bobcat"),
    ("15_01", "Bulldozer"),
    ("15_02", "Piledriver"),  // AMD Abu Dhabi / Warsaw
    ("15_10", "Piledriver"),  // AMD Trinity
    ("15_13", "Piledriver"),  // AMD Richland
    ("15_30", "Steamroller"), // AMD Kaveri
    ("15_38", "Steamroller"), // AMD Godavari
    ("15_60", "Excavator"),   // AMD Carizzo
    ("15_65", "Excavator"),   // AMD Bristol Ridge
    ("15_70", "Excavator"),   // AMD Stoney Ridge
    ("16_00", "Jaguar"),      // AMD APUs Beema, Mullins, Steppe & Crowned Eagle
    ("16_30", "Puma"),        // AMD APUs Kabini, Temash, Kyoto
    ("17_01", "Zen"),         // AMD Summit Ridge
    ("17_08", "Zen+"),        // AMD Pinacle Ridge
    ("17_11", "Zen"),         // AMD Raven Ridge
    ("17_18", "Zen+"),        // AMD Picasso
    ("17_20", "Zen"),         // AMD Dali
    ("17_60", "Zen2"),        // AMD Renoir
    ("17_68", "Zen2"),        // AMD Lucienne
    ("17_71", "Zen2"),        // AMD Matisse
    ("17_A0", "Zen2"),        // AMD Mendocino
    ("19_21", "Zen3"),        // AMD Vermeer
    ("19_44", "Zen3+"),       // AMD Rembrandt
    ("19_50", "Zen3"),        // AMD Cezanne
    ("19_61", "Zen4"),        // AMD Dragon Range
    ("19_74", "Zen4"),        // AMD Phoenix
];

/// `CpuUarchTableCmp`: orders the table entries by their family and model key.
pub fn cpu_uarch_table_cmp(a: &(&str, &str), b: &(&str, &str)) -> bool {
    a.0 < b.0
}

/// `GetCpuUarch`: the microarchitecture of an Intel or AMD CPU, or an empty
/// string for other vendors and for unknown models.
pub fn get_cpu_uarch(cpuid: &CpuIdentity) -> String {
    if cpuid.vendor != "GenuineIntel" && cpuid.vendor != "AuthenticAMD" {
        return String::new();
    }
    let family_model = format!("{:02X}_{:02X}", cpuid.family, cpuid.model);
    // std::lower_bound over the table, which is sorted by key.
    let key = (family_model.as_str(), "");
    let index = CPU_UARCH_TABLE.partition_point(|entry| cpu_uarch_table_cmp(entry, &key));
    match CPU_UARCH_TABLE.get(index) {
        Some(entry) if entry.0 == family_model => entry.1.to_owned(),
        _ => String::new(),
    }
}

/// `SimplifyCPUModelName`: spaces become '-', "(R)" is removed, and the result
/// is lower case.
pub fn simplify_cpu_model_name(model_name: &str) -> String {
    model_name
        .replace(' ', "-")
        .replace("(R)", "")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeCpuInfo;

    impl CpuInfo for FakeCpuInfo {
        fn operating_system_architecture(&self) -> String {
            "x86_64".to_owned()
        }
        fn kernel_version(&self) -> String {
            "5.15.0-chromeos".to_owned()
        }
        fn operating_system_version(&self) -> String {
            "Linux 6.1".to_owned()
        }
        fn cpu_vendor_name(&self) -> String {
            "GenuineIntel".to_owned()
        }
        fn cpu_family(&self) -> i32 {
            6
        }
        fn cpu_model(&self) -> i32 {
            0x3a
        }
        fn cpu_brand(&self) -> String {
            "Intel(R) Celeron(R) 2955U @ 1.40GHz".to_owned()
        }
    }

    fn cpu(arch: &str, vendor: &str, family: i32, model: i32) -> CpuIdentity {
        CpuIdentity {
            arch: arch.to_owned(),
            vendor: vendor.to_owned(),
            family,
            model,
            model_name: String::new(),
            ..CpuIdentity::default()
        }
    }

    #[test]
    fn get_cpu_identity_reads_the_release_by_platform() {
        let linux = get_cpu_identity(&FakeCpuInfo, false);
        assert_eq!(linux.release, "Linux 6.1");
        assert_eq!(linux.arch, "x86_64");
        assert_eq!(linux.family, 6);
        assert_eq!(linux.model, 0x3a);
        let chromeos = get_cpu_identity(&FakeCpuInfo, true);
        assert_eq!(chromeos.release, "5.15.0-chromeos");
    }

    #[test]
    fn cpu_uarch_table_is_sorted() {
        assert!(CPU_UARCH_TABLE
            .windows(2)
            .all(|pair| cpu_uarch_table_cmp(&pair[0], &pair[1])));
    }

    #[test]
    fn default_commands_based_on_uarch_ivy_bridge() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "GenuineIntel", 0x06, 0x3a)),
            "IvyBridge"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_sandy_bridge() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "GenuineIntel", 0x06, 0x2a)),
            "SandyBridge"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_goldmont_plus() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "GenuineIntel", 0x06, 0x7a)),
            "GoldmontPlus"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_tigerlake() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "GenuineIntel", 0x06, 0x8c)),
            "Tigerlake"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_excavator() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "AuthenticAMD", 0x15, 0x70)),
            "Excavator"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_zen() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "AuthenticAMD", 0x17, 0x01)),
            "Zen"
        );
    }

    #[test]
    fn default_commands_based_on_uarch_zen2() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "AuthenticAMD", 0x17, 0x60)),
            "Zen2"
        );
    }

    #[test]
    fn default_commands_based_on_arch_x86_32() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86", "GenuineIntel", 0x06, 0x2f)),
            "Westmere"
        );
    }

    #[test]
    fn default_commands_based_on_arch_unknown() {
        assert_eq!(get_cpu_uarch(&cpu("x86_64", "NotIntelOrAmd", 0, 0)), "");
    }

    #[test]
    fn default_commands_based_on_arch_unknown_upper_bound() {
        assert_eq!(
            get_cpu_uarch(&cpu("x86_64", "GenuineIntel", 0xff, 0xff)),
            ""
        );
    }

    #[test]
    fn simplify_cpu_model_name_test() {
        assert_eq!(simplify_cpu_model_name(""), "");
        assert_eq!(
            simplify_cpu_model_name("Intel(R) Celeron(R) 2955U @ 1.40GHz"),
            "intel-celeron-2955u-@-1.40ghz"
        );
        assert_eq!(
            simplify_cpu_model_name("ARMv7 Processor rev 3 (v7l)"),
            "armv7-processor-rev-3-(v7l)"
        );
    }
}
