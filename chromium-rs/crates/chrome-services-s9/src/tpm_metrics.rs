// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/util_win/tpm_metrics.h` and `.cc`.
//!
//! The C++ loads `TpmCoreProvisioning.dll` and reads its functions with
//! `GetFunctionPointer`. Here the library is the trait [`TpmCoreProvisioning`],
//! and loading it is the trait [`TpmLibraryLoader`]. The logic of the C++ is
//! all here: the list of approved ids, the two-call reads of the wide strings,
//! and the histogram.

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto_TpmIdentifier;

/// The name of the library, as the C++ loads it with `LoadSystemLibrary`.
pub const TPM_LIBRARY_NAME: &str = "TpmCoreProvisioning.dll";

/// The histogram that records whether the id is not approved.
pub const UNKNOWN_ID_HISTOGRAM: &str = "UMA.TPMMetricsProvider.UnknownID";

/// The ids that map to approved vendors as reported by the trusted computing
/// group. If the TPM id is not listed here, it is marked as such and no other
/// data on the TPM is gathered.
const APPROVED_TPM_IDS: [u32; 26] = [
    1095582720, 1095652352, 1096043852, 1129530191, 1380926275, 1179408723, 1196379975, 1213221120,
    1112687437, 1213220096, 1212765001, 1229081856, 1229346816, 1229870147, 1279610368, 1297303124,
    1314082080, 1314150912, 1314145024, 1363365709, 1397576526, 1397641984, 1397576515, 1398033696,
    1415073280, 1464156928,
];

/// The functions of the library that return wide strings. Each takes a size
/// out-parameter, and a buffer for the string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TpmWideFunction {
    /// `TpmGet_ManufacturerVersion`.
    ManufacturerVersion,
    /// `TpmGet_ManufacturerVersionInfo`.
    ManufacturerVersionInfo,
    /// `TpmGet_SpecVersion`.
    SpecVersion,
}

impl TpmWideFunction {
    /// The name of the function in the library.
    pub fn name(self) -> &'static str {
        match self {
            Self::ManufacturerVersion => "TpmGet_ManufacturerVersion",
            Self::ManufacturerVersionInfo => "TpmGet_ManufacturerVersionInfo",
            Self::SpecVersion => "TpmGet_SpecVersion",
        }
    }
}

/// The functions of the `TpmCoreProvisioning.dll` library that this port calls.
pub trait TpmCoreProvisioning {
    /// `TpmGet_ManufacturerId(&id)`: the id, if the function is in the library
    /// and returns 0. `None` otherwise.
    fn manufacturer_id(&self) -> Option<u32>;

    /// One call of a wide-string function: `f(&size, buffer)`, where `buffer` is
    /// `None` for the first call, which only sets `size`. Returns the status the
    /// function returns, or `None` if the function is not in the library.
    fn wide_string_call(
        &self,
        function: TpmWideFunction,
        size: &mut u32,
        buffer: Option<&mut [u16]>,
    ) -> Option<u32>;
}

/// `LoadSystemLibrary`: loads the library, or returns `None` if it cannot be
/// loaded.
pub trait TpmLibraryLoader {
    /// Loads the library with this name.
    fn load_system_library(&self, name: &str) -> Option<Box<dyn TpmCoreProvisioning>>;
}

/// Reads one wide-string function the way the C++ does: a call with no buffer
/// gives the size, and a second call writes the string into a buffer of that
/// size. `base::WriteInto(&str, size)` makes a string of `size - 1` characters,
/// so the terminating NUL is not part of the result.
///
/// A function that is not in the library gives an empty string.
fn read_wide_string(library: &dyn TpmCoreProvisioning, function: TpmWideFunction) -> String {
    let mut size = 0u32;
    if library.wide_string_call(function, &mut size, None) != Some(0) {
        return String::new();
    }
    let capacity = size as usize;
    let mut buffer = vec![0u16; capacity];
    // The status of the second call is not checked, as in the C++.
    let _ = library.wide_string_call(function, &mut size, Some(&mut buffer));
    // A size of 0 gives an empty string.
    let length = capacity.saturating_sub(1);
    // `base::SysWideToUTF8` replaces the invalid UTF-16 with U+FFFD.
    String::from_utf16_lossy(&buffer[..length])
}

/// `GetTpmIdentifier()`: the identifier of the TPM, if it is from an approved
/// vendor and the library gives its values. Records `UNKNOWN_ID_HISTOGRAM` once
/// the id is read.
pub fn get_tpm_identifier(
    loader: &dyn TpmLibraryLoader,
    histograms: &Histograms,
) -> Option<SystemProfileProto_TpmIdentifier> {
    let library = loader.load_system_library(TPM_LIBRARY_NAME)?;
    let id = library.manufacturer_id()?;

    let approved_tpm_id = APPROVED_TPM_IDS.contains(&id);
    histograms.record(UNKNOWN_ID_HISTOGRAM, i64::from(!approved_tpm_id));
    // If the TPM ID is not in the list of approved ID detailed metrics are not
    // reported.
    if !approved_tpm_id {
        return None;
    }

    let manufacturer_version =
        read_wide_string(library.as_ref(), TpmWideFunction::ManufacturerVersion);
    let manufacturer_version_info =
        read_wide_string(library.as_ref(), TpmWideFunction::ManufacturerVersionInfo);
    let tpm_spec_version = read_wide_string(library.as_ref(), TpmWideFunction::SpecVersion);

    let mut identifier = SystemProfileProto_TpmIdentifier {
        manufacturer_id: Some(id),
        ..Default::default()
    };
    if !manufacturer_version.is_empty() {
        identifier.manufacturer_version = Some(manufacturer_version);
    }
    if !manufacturer_version_info.is_empty() {
        identifier.manufacturer_version_info = Some(manufacturer_version_info);
    }
    if !tpm_spec_version.is_empty() {
        identifier.tpm_specific_version = Some(tpm_spec_version);
    }
    Some(identifier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The strings that the fake library gives. Each is written with its NUL.
    #[derive(Clone, Default)]
    struct FakeLibrary {
        id: Option<u32>,
        version: Option<&'static str>,
        version_info: Option<&'static str>,
        spec: Option<&'static str>,
        calls: Rc<RefCell<Vec<&'static str>>>,
    }

    /// Writes the text of a wide string and its NUL into the buffer, the way
    /// the library does, and sets `size` to the length with the NUL.
    fn write_text(text: &str, size: &mut u32, buffer: Option<&mut [u16]>) -> u32 {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        match buffer {
            None => *size = wide.len() as u32,
            Some(buffer) => {
                let n = buffer.len().min(wide.len());
                buffer[..n].copy_from_slice(&wide[..n]);
                *size = wide.len() as u32;
            }
        }
        0
    }

    impl TpmCoreProvisioning for FakeLibrary {
        fn manufacturer_id(&self) -> Option<u32> {
            self.calls.borrow_mut().push("id");
            self.id
        }

        fn wide_string_call(
            &self,
            function: TpmWideFunction,
            size: &mut u32,
            buffer: Option<&mut [u16]>,
        ) -> Option<u32> {
            let (text, name) = match function {
                TpmWideFunction::ManufacturerVersion => (self.version, "version"),
                TpmWideFunction::ManufacturerVersionInfo => (self.version_info, "info"),
                TpmWideFunction::SpecVersion => (self.spec, "spec"),
            };
            self.calls.borrow_mut().push(name);
            let text = text?;
            Some(write_text(text, size, buffer))
        }
    }

    /// Gives the one library, or none.
    struct FakeLoader {
        library: Option<FakeLibrary>,
        loads: Rc<RefCell<Vec<String>>>,
    }

    impl TpmLibraryLoader for FakeLoader {
        fn load_system_library(&self, name: &str) -> Option<Box<dyn TpmCoreProvisioning>> {
            self.loads.borrow_mut().push(name.to_string());
            self.library
                .clone()
                .map(|library| Box::new(library) as Box<dyn TpmCoreProvisioning>)
        }
    }

    fn approved_library() -> FakeLibrary {
        FakeLibrary {
            id: Some(1229346816),
            version: Some("7.2"),
            version_info: Some("info text"),
            spec: Some("2.0"),
            calls: Rc::default(),
        }
    }

    fn loader(library: Option<FakeLibrary>) -> FakeLoader {
        FakeLoader {
            library,
            loads: Rc::default(),
        }
    }

    #[test]
    fn approved_tpm_reports_every_value() {
        let histograms = Histograms::default();
        let identifier = get_tpm_identifier(&loader(Some(approved_library())), &histograms)
            .expect("an identifier");
        assert_eq!(identifier.manufacturer_id, Some(1229346816));
        assert_eq!(identifier.manufacturer_version.as_deref(), Some("7.2"));
        assert_eq!(
            identifier.manufacturer_version_info.as_deref(),
            Some("info text")
        );
        assert_eq!(identifier.tpm_specific_version.as_deref(), Some("2.0"));
        assert_eq!(histograms.samples(UNKNOWN_ID_HISTOGRAM), vec![0]);
    }

    #[test]
    fn unknown_tpm_records_the_histogram_and_stops() {
        let histograms = Histograms::default();
        let library = FakeLibrary {
            id: Some(42),
            ..approved_library()
        };
        let calls = Rc::clone(&library.calls);
        assert_eq!(
            get_tpm_identifier(&loader(Some(library)), &histograms),
            None
        );
        assert_eq!(histograms.samples(UNKNOWN_ID_HISTOGRAM), vec![1]);
        // Only the id is read.
        assert_eq!(*calls.borrow(), vec!["id"]);
    }

    #[test]
    fn library_that_does_not_load_gives_nothing_and_no_histogram() {
        let histograms = Histograms::default();
        let loader = loader(None);
        assert_eq!(get_tpm_identifier(&loader, &histograms), None);
        assert_eq!(*loader.loads.borrow(), vec![TPM_LIBRARY_NAME.to_string()]);
        assert_eq!(histograms.total(UNKNOWN_ID_HISTOGRAM), 0);
    }

    #[test]
    fn missing_manufacturer_id_gives_nothing_and_no_histogram() {
        let histograms = Histograms::default();
        let library = FakeLibrary {
            id: None,
            ..approved_library()
        };
        assert_eq!(
            get_tpm_identifier(&loader(Some(library)), &histograms),
            None
        );
        assert_eq!(histograms.total(UNKNOWN_ID_HISTOGRAM), 0);
    }

    #[test]
    fn missing_strings_leave_their_fields_unset() {
        let histograms = Histograms::default();
        let library = FakeLibrary {
            version: None,
            spec: Some(""),
            ..approved_library()
        };
        let identifier =
            get_tpm_identifier(&loader(Some(library)), &histograms).expect("an identifier");
        assert_eq!(identifier.manufacturer_id, Some(1229346816));
        assert_eq!(identifier.manufacturer_version, None);
        assert_eq!(
            identifier.manufacturer_version_info.as_deref(),
            Some("info text")
        );
        // A string of only the NUL is empty, so it is left unset.
        assert_eq!(identifier.tpm_specific_version, None);
    }

    #[test]
    fn every_approved_id_is_approved() {
        assert_eq!(APPROVED_TPM_IDS.len(), 26);
        assert_eq!(APPROVED_TPM_IDS[0], 1095582720);
        assert_eq!(APPROVED_TPM_IDS[25], 1464156928);
        assert!(APPROVED_TPM_IDS.contains(&1314145024));
        assert!(!APPROVED_TPM_IDS.contains(&0));
    }

    #[test]
    fn read_wide_string_stops_before_the_nul() {
        let library = approved_library();
        assert_eq!(
            read_wide_string(&library, TpmWideFunction::ManufacturerVersion),
            "7.2"
        );
        assert_eq!(
            read_wide_string(&library, TpmWideFunction::SpecVersion),
            "2.0"
        );
    }

    #[test]
    fn function_names_are_the_library_names() {
        assert_eq!(TpmWideFunction::SpecVersion.name(), "TpmGet_SpecVersion");
        assert_eq!(
            TpmWideFunction::ManufacturerVersionInfo.name(),
            "TpmGet_ManufacturerVersionInfo"
        );
    }
}
