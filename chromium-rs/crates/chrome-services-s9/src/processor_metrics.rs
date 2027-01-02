// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/util_win/processor_metrics.h` and `.cc`.
//!
//! The C++ reads the processor and the hypervisor with WMI, and asks the
//! kernel32 library about CET and enclaves. Those calls are the trait
//! [`ProcessorPlatform`], and the WMI objects are [`WmiServices`] and
//! [`WmiObject`]. The logic that picks the histograms is all here.
//!
//! The `chrome::mojom::ProcessorMetrics` interface is not in `chromium-mojom`.
//! It has one method, so it is the trait [`ProcessorMetrics`] here.

use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// `chrome::mojom::ProcessorMetrics`, which has the one method of the C++
/// interface. The reply is the callback.
pub trait ProcessorMetrics {
    /// `RecordProcessorMetrics(callback)`.
    fn record_processor_metrics(&self, callback: Box<dyn FnOnce()>);
}

/// A value of a WMI property. The C++ has the `VARIANT` types; only the two
/// that are read are named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WmiValue {
    /// `VT_BOOL`.
    Bool(bool),
    /// `VT_I4`.
    I4(i32),
    /// Any other type.
    Other,
}

/// One object of a WMI query result: `IWbemClassObject`.
pub trait WmiObject {
    /// `Get(name)`. `None` if the property could not be read.
    fn get(&self, name: &str) -> Option<WmiValue>;
}

/// `IWbemServices`.
pub trait WmiServices {
    /// `ExecQuery` with the WQL `query`, and `Next` for its first object. `None`
    /// if either fails, or if there is no object. The C++ returns in each of
    /// these cases.
    fn query_first_object(&self, query: &str) -> Option<Box<dyn WmiObject>>;
}

/// The enclave types that the C++ asks about. The platform maps each one to
/// the `ENCLAVE_TYPE_*` value of the operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnclaveType {
    /// `ENCLAVE_TYPE_SGX`, histogram "SGX".
    Sgx,
    /// `ENCLAVE_TYPE_SGX2`, histogram "SGX2".
    Sgx2,
    /// `ENCLAVE_TYPE_VBS`, histogram "VBS".
    Vbs,
    /// `ENCLAVE_TYPE_VBS_BASIC`, histogram "VBSBasic".
    VbsBasic,
}

impl EnclaveType {
    /// The name in the histogram `Windows.Enclave.<name>.Available`.
    pub fn histogram_name(self) -> &'static str {
        match self {
            Self::Sgx => "SGX",
            Self::Sgx2 => "SGX2",
            Self::Vbs => "VBS",
            Self::VbsBasic => "VBSBasic",
        }
    }
}

/// The operating system calls that the metrics need.
pub trait ProcessorPlatform {
    /// Initializes COM for the multithreaded apartment, and connects to the
    /// local WMI service, as `CreateLocalWmiConnection(true, ...)` does. `None`
    /// if either fails.
    fn create_local_wmi_connection(&self) -> Option<Box<dyn WmiServices>>;

    /// `IsUserCetAvailableInEnvironment(USER_CET_ENVIRONMENT_WIN32_PROCESS)`.
    /// `false` if the function is not exported by kernel32.
    fn is_user_cet_available_in_environment(&self) -> bool;

    /// `GetProcessMitigationPolicy` for the user shadow stack policy: the
    /// `EnableUserShadowStack` value, or `None` if the call fails.
    fn user_shadow_stack_enabled(&self) -> Option<bool>;

    /// `IsEnclaveTypeSupported(type)`. `false` if the function is not exported.
    fn is_enclave_type_supported(&self, enclave_type: EnclaveType) -> bool;
}

/// `static constexpr wchar_t kQueryProcessor[]` of `RecordHypervStatusFromWMI`.
const QUERY_HYPERV: &str = "SELECT HypervisorPresent FROM Win32_ComputerSystem";
/// The query of `RecordProcessorMetricsFromWMI`.
const QUERY_PROCESSOR: &str = "SELECT Family,VirtualizationFirmwareEnabled FROM Win32_Processor";

/// `GetClassObject(class_object, name, variant)` of the C++. It is not a COM
/// class factory: it reads one property of a WMI object, with
/// `IWbemClassObject::Get`. `None` if the read fails.
fn get_class_object(object: &dyn WmiObject, name: &str) -> Option<WmiValue> {
    object.get(name)
}

/// `RecordHypervStatusFromWMI`.
fn record_hyperv_status_from_wmi(services: &dyn WmiServices, histograms: &Histograms) {
    let Some(object) = services.query_first_object(QUERY_HYPERV) else {
        return;
    };
    if let Some(WmiValue::Bool(present)) = get_class_object(object.as_ref(), "HypervisorPresent") {
        histograms.record("Windows.HypervPresent", i64::from(present));
    }
}

/// `RecordProcessorMetricsFromWMI`.
fn record_processor_metrics_from_wmi(services: &dyn WmiServices, histograms: &Histograms) {
    let Some(object) = services.query_first_object(QUERY_PROCESSOR) else {
        return;
    };
    if let Some(WmiValue::I4(family)) = get_class_object(object.as_ref(), "Family") {
        histograms.record("Windows.ProcessorFamily", i64::from(family));
    }
    if let Some(WmiValue::Bool(enabled)) =
        get_class_object(object.as_ref(), "VirtualizationFirmwareEnabled")
    {
        histograms.record(
            "Windows.ProcessorVirtualizationFirmwareEnabled",
            i64::from(enabled),
        );
    }
}

/// `RecordCetAvailability`.
fn record_cet_availability(platform: &dyn ProcessorPlatform, histograms: &Histograms) {
    let available = platform.is_user_cet_available_in_environment();
    histograms.record("Windows.CetAvailable", i64::from(available));
    if available {
        if let Some(enabled) = platform.user_shadow_stack_enabled() {
            histograms.record("Windows.CetEnabled", i64::from(enabled));
        }
    }
}

/// `RecordEnclaveAvailabilityInternal` for each of the enclave types.
fn record_enclave_availability(platform: &dyn ProcessorPlatform, histograms: &Histograms) {
    for enclave_type in [
        EnclaveType::Sgx,
        EnclaveType::Sgx2,
        EnclaveType::Vbs,
        EnclaveType::VbsBasic,
    ] {
        let is_supported = platform.is_enclave_type_supported(enclave_type);
        histograms.record(
            &format!(
                "Windows.Enclave.{}.Available",
                enclave_type.histogram_name()
            ),
            i64::from(is_supported),
        );
    }
}

/// `RecordProcessorMetricsImpl`.
fn record_processor_metrics_impl(platform: &dyn ProcessorPlatform, histograms: &Histograms) {
    // These metrics do not require a WMI connection.
    record_cet_availability(platform, histograms);
    record_enclave_availability(platform, histograms);

    if let Some(services) = platform.create_local_wmi_connection() {
        record_processor_metrics_from_wmi(services.as_ref(), histograms);
        record_hyperv_status_from_wmi(services.as_ref(), histograms);
    }
}

/// `RecordProcessorMetricsForTesting()`.
pub fn record_processor_metrics_for_testing(
    platform: &dyn ProcessorPlatform,
    histograms: &Histograms,
) {
    record_processor_metrics_impl(platform, histograms);
}

/// `ProcessorMetricsImpl`: serves `ProcessorMetrics` over a Mojo pipe.
pub struct ProcessorMetricsImpl {
    platform: Rc<dyn ProcessorPlatform>,
    histograms: Histograms,
    /// `receiver_`. It is kept here so that the pipe stays open.
    _receiver: Receiver<dyn ProcessorMetrics>,
}

/// The target of the receiver. It holds the implementation only weakly, so
/// that the implementation does not own the receiver that it binds.
struct ReceiverTarget {
    owner: Weak<ProcessorMetricsImpl>,
}

impl ProcessorMetrics for ReceiverTarget {
    fn record_processor_metrics(&self, callback: Box<dyn FnOnce()>) {
        if let Some(owner) = self.owner.upgrade() {
            owner.record_processor_metrics(callback);
        }
    }
}

impl ProcessorMetricsImpl {
    /// `ProcessorMetricsImpl(receiver)`: binds the receiver to this object.
    pub fn new(
        platform: Rc<dyn ProcessorPlatform>,
        histograms: Histograms,
        receiver: PendingReceiver<dyn ProcessorMetrics>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let target: Rc<dyn ProcessorMetrics> = Rc::new(ReceiverTarget {
                owner: weak.clone(),
            });
            Self {
                platform,
                histograms,
                _receiver: receiver.bind(target),
            }
        })
    }

    /// `RecordProcessorMetrics(callback)`: records the metrics, then runs the
    /// callback.
    fn record_processor_metrics(&self, callback: Box<dyn FnOnce()>) {
        record_processor_metrics_impl(self.platform.as_ref(), &self.histograms);
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A WMI object with the given properties.
    struct FakeObject {
        values: BTreeMap<&'static str, WmiValue>,
    }

    impl WmiObject for FakeObject {
        fn get(&self, name: &str) -> Option<WmiValue> {
            self.values.get(name).copied()
        }
    }

    /// The WMI service of the fake. It answers each query with the object of
    /// the query, and records the queries.
    #[derive(Default)]
    struct FakeWmi {
        processor: Option<BTreeMap<&'static str, WmiValue>>,
        computer: Option<BTreeMap<&'static str, WmiValue>>,
        queries: Rc<RefCell<Vec<String>>>,
    }

    impl WmiServices for FakeWmi {
        fn query_first_object(&self, query: &str) -> Option<Box<dyn WmiObject>> {
            self.queries.borrow_mut().push(query.to_string());
            let values = if query == QUERY_PROCESSOR {
                self.processor.clone()
            } else if query == QUERY_HYPERV {
                self.computer.clone()
            } else {
                None
            }?;
            Some(Box::new(FakeObject { values }))
        }
    }

    /// The platform of the fake.
    struct FakePlatform {
        cet_available: bool,
        shadow_stack: Option<bool>,
        enclaves: Vec<EnclaveType>,
        wmi: Option<FakeWmi>,
    }

    impl ProcessorPlatform for FakePlatform {
        fn create_local_wmi_connection(&self) -> Option<Box<dyn WmiServices>> {
            let wmi = self.wmi.as_ref()?;
            Some(Box::new(FakeWmi {
                processor: wmi.processor.clone(),
                computer: wmi.computer.clone(),
                queries: Rc::clone(&wmi.queries),
            }))
        }
        fn is_user_cet_available_in_environment(&self) -> bool {
            self.cet_available
        }
        fn user_shadow_stack_enabled(&self) -> Option<bool> {
            self.shadow_stack
        }
        fn is_enclave_type_supported(&self, enclave_type: EnclaveType) -> bool {
            self.enclaves.contains(&enclave_type)
        }
    }

    fn full_wmi() -> FakeWmi {
        FakeWmi {
            processor: Some(BTreeMap::from([
                ("Family", WmiValue::I4(198)),
                ("VirtualizationFirmwareEnabled", WmiValue::Bool(true)),
            ])),
            computer: Some(BTreeMap::from([(
                "HypervisorPresent",
                WmiValue::Bool(false),
            )])),
            queries: Rc::default(),
        }
    }

    #[test]
    fn records_every_metric_with_a_wmi_connection() {
        let histograms = Histograms::default();
        let platform = FakePlatform {
            cet_available: true,
            shadow_stack: Some(true),
            enclaves: vec![EnclaveType::Sgx, EnclaveType::VbsBasic],
            wmi: Some(full_wmi()),
        };
        record_processor_metrics_for_testing(&platform, &histograms);

        assert_eq!(histograms.samples("Windows.ProcessorFamily"), vec![198]);
        assert_eq!(
            histograms.samples("Windows.ProcessorVirtualizationFirmwareEnabled"),
            vec![1]
        );
        assert_eq!(histograms.samples("Windows.HypervPresent"), vec![0]);
        assert_eq!(histograms.samples("Windows.CetAvailable"), vec![1]);
        assert_eq!(histograms.samples("Windows.CetEnabled"), vec![1]);
        assert_eq!(histograms.samples("Windows.Enclave.SGX.Available"), vec![1]);
        assert_eq!(
            histograms.samples("Windows.Enclave.SGX2.Available"),
            vec![0]
        );
        assert_eq!(histograms.samples("Windows.Enclave.VBS.Available"), vec![0]);
        assert_eq!(
            histograms.samples("Windows.Enclave.VBSBasic.Available"),
            vec![1]
        );
    }

    #[test]
    fn cet_enabled_is_skipped_when_cet_is_not_available() {
        let histograms = Histograms::default();
        let platform = FakePlatform {
            cet_available: false,
            shadow_stack: Some(true),
            enclaves: vec![],
            wmi: None,
        };
        record_processor_metrics_for_testing(&platform, &histograms);
        assert_eq!(histograms.samples("Windows.CetAvailable"), vec![0]);
        assert_eq!(histograms.total("Windows.CetEnabled"), 0);
    }

    #[test]
    fn failed_policy_read_records_no_cet_enabled() {
        let histograms = Histograms::default();
        let platform = FakePlatform {
            cet_available: true,
            shadow_stack: None,
            enclaves: vec![],
            wmi: None,
        };
        record_processor_metrics_for_testing(&platform, &histograms);
        assert_eq!(histograms.samples("Windows.CetAvailable"), vec![1]);
        assert_eq!(histograms.total("Windows.CetEnabled"), 0);
    }

    #[test]
    fn no_wmi_connection_skips_the_wmi_metrics() {
        let histograms = Histograms::default();
        let platform = FakePlatform {
            cet_available: false,
            shadow_stack: None,
            enclaves: vec![],
            wmi: None,
        };
        record_processor_metrics_for_testing(&platform, &histograms);
        assert_eq!(histograms.total("Windows.ProcessorFamily"), 0);
        assert_eq!(histograms.total("Windows.HypervPresent"), 0);
        // The enclave metrics are still recorded, as false.
        assert_eq!(histograms.samples("Windows.Enclave.SGX.Available"), vec![0]);
    }

    #[test]
    fn wrong_types_and_missing_objects_record_nothing() {
        let histograms = Histograms::default();
        let mut wmi = full_wmi();
        wmi.processor = Some(BTreeMap::from([
            ("Family", WmiValue::Other),
            ("VirtualizationFirmwareEnabled", WmiValue::I4(1)),
        ]));
        wmi.computer = None;
        let queries = Rc::clone(&wmi.queries);
        let platform = FakePlatform {
            cet_available: false,
            shadow_stack: None,
            enclaves: vec![],
            wmi: Some(wmi),
        };
        record_processor_metrics_for_testing(&platform, &histograms);
        assert_eq!(histograms.total("Windows.ProcessorFamily"), 0);
        assert_eq!(
            histograms.total("Windows.ProcessorVirtualizationFirmwareEnabled"),
            0
        );
        assert_eq!(histograms.total("Windows.HypervPresent"), 0);
        assert_eq!(
            *queries.borrow(),
            vec![QUERY_PROCESSOR.to_string(), QUERY_HYPERV.to_string()]
        );
    }

    #[test]
    fn impl_records_and_runs_the_callback() {
        let histograms = Histograms::default();
        let platform: Rc<dyn ProcessorPlatform> = Rc::new(FakePlatform {
            cet_available: false,
            shadow_stack: None,
            enclaves: vec![],
            wmi: None,
        });
        let queue = chromium_base::task::TaskQueue::default();
        let (pending_remote, pending_receiver) =
            chromium_mojom::bindings::pipe::<dyn ProcessorMetrics>(&queue);
        let _implementation =
            ProcessorMetricsImpl::new(platform, histograms.clone(), pending_receiver);

        let replied = Rc::new(RefCell::new(0));
        let replied_in_callback = Rc::clone(&replied);
        let remote = pending_remote.bind();
        remote.call(move |metrics| {
            metrics.record_processor_metrics(Box::new(move || {
                *replied_in_callback.borrow_mut() += 1;
            }));
        });
        queue.run_until_idle();
        assert_eq!(*replied.borrow(), 1);
        assert_eq!(histograms.total("Windows.CetAvailable"), 1);
    }
}
