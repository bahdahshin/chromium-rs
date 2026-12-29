// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/use_case/use_case.h`
//! and `.cc`.

use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    FresnelImportDataRequest, MarketSegment,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfResponse, RlwePlaintextId,
};
use components_prefs_s2::pref_service::PrefService;
use components_variations_s2::channel::Channel;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use super::psm_client_manager::{PsmClientLibrary, PsmClientManager};

/// The network traffic annotation text of the check membership request.
const CHECK_MEMBERSHIP_ANNOTATION: &str = r#"
        semantics {
          sender: "Fresnel Report"
          description:
            "Check the status of the Chrome OS devices in a private "
            "set, through Private Set Membership (PSM) services."
          trigger: "Chrome OS client makes this network request and records "
                   "the device activity when the default network changes"
          data: "Google API Key."
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
              email: "hirthanan@google.com"
            }
            contacts {
              email: "chromeos-data-eng@google.com"
            }
          }
          user_data {
            type: ACCESS_TOKEN
          }
          last_reviewed: "2023-07-05"
        }
        policy {
          cookies_allowed: NO
          setting: "This feature cannot be disabled in settings."
          policy_exception_justification: "Not implemented."
        }"#;

/// The network traffic annotation text of the check in request.
const CHECK_IN_ANNOTATION: &str = r#"
        semantics {
          sender: "Fresnel Report"
          description:
                  "After checking that the Chrome device doesn't have the "
                  "membership of PSM, Chrome devices make an 'import network' "
                  "request which lets Fresnel Service import data into "
                  "PSM storage and Google web server Logs. Fresnel Service "
                  "is operating system images to be retrieved and provisioned "
                  "from anywhere internet access is available. So when a new "
                  "Chrome OS device joins a LAN, it gets added to the Private "
                  "Set of that LAN. The import request contains an encrypted "
                  "derived device id, and metadata used to calculate churn."
          trigger: "Chrome OS client makes this network request and records "
                   "the device activity when the default network changes"
          data: "Google API Key and metadata that is used to count device actives and churn."
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
              email: "hirthanan@google.com"
            }
            contacts {
              email: "chromeos-data-eng@google.com"
            }
          }
          user_data {
            type: ACCESS_TOKEN
            type: OTHER
          }
          last_reviewed: "2023-07-05"
        }
        policy {
          cookies_allowed: NO
          setting: "This feature cannot be disabled in settings."
          policy_exception_justification: "Not implemented."
        }"#;

/// Fields used in setting the device active metadata, that are explicitly
/// required from outside of ash-chrome, because of the dependency limits on the
/// chrome browser.
#[derive(Clone, Debug, PartialEq)]
pub struct ChromeDeviceMetadataParameters {
    pub chrome_channel: Channel,
    pub market_segment: MarketSegment,
    pub last_powerwash_week: String,
}

/// Helper that groups the parameters of the use cases.
///
/// The C++ holds raw pointers to the pref service and to the PSM client manager,
/// whose owner keeps them alive. They are borrowed here. A null pointer is `None`.
pub struct UseCaseParameters<'a, L: PsmClientLibrary> {
    // The device's online timestamp, adjusted to Pacific Time. Base::Time methods
    // on it are PST disguised as UTC.
    active_ts: Time,
    // The device metadata parameters passed by chrome.
    chrome_device_params: ChromeDeviceMetadataParameters,
    // Creates the SimpleURLLoader objects that send requests to Fresnel.
    url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    // High entropy seed used to generate pseudonymous ids when importing.
    high_entropy_seed: String,
    // Persists the fresnel pref key/value pairs over device restarts.
    local_state: Option<&'a PrefService>,
    // Generates the PSM RLWE client.
    psm_client_manager: Option<&'a PsmClientManager<L>>,
}

impl<'a, L: PsmClientLibrary> UseCaseParameters<'a, L> {
    pub fn new(
        active_ts: Time,
        chrome_device_params: ChromeDeviceMetadataParameters,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        high_entropy_seed: &str,
        local_state: Option<&'a PrefService>,
        psm_client_manager: Option<&'a PsmClientManager<L>>,
    ) -> Self {
        Self {
            active_ts,
            chrome_device_params,
            url_loader_factory,
            high_entropy_seed: high_entropy_seed.to_owned(),
            local_state,
            psm_client_manager,
        }
    }

    pub fn get_active_ts(&self) -> Time {
        self.active_ts
    }

    /// Used to generate the device metadata sent in the import request.
    pub fn get_chrome_device_params(&self) -> &ChromeDeviceMetadataParameters {
        &self.chrome_device_params
    }

    /// Used to create the URL loader objects that send network requests to Fresnel.
    pub fn get_url_loader_factory(&self) -> Option<Rc<dyn SharedURLLoaderFactory>> {
        self.url_loader_factory.clone()
    }

    /// Used to generate the pseudonymous id sent in the import request.
    pub fn get_high_entropy_seed(&self) -> &str {
        &self.high_entropy_seed
    }

    /// The pref service that holds the fresnel pref key/value pairs.
    pub fn get_local_state(&self) -> Option<&'a PrefService> {
        self.local_state
    }

    /// Used to allow passing the real and the fake PSM client.
    pub fn get_psm_client_manager(&self) -> Option<&'a PsmClientManager<L>> {
        self.psm_client_manager
    }
}

/// `UseCase`: the base of each use case that reports to the Fresnel server.
///
/// The C++ class holds the parameters in `params_`. An implementor of this trait
/// must return them from [`UseCase::get_params`].
pub trait UseCase<'a, L: PsmClientLibrary> {
    /// Execute the reporting flow to the Fresnel server, using private set
    /// membership. The callback is run before this returns.
    fn run(&mut self, callback: Box<dyn FnOnce() + 'a>);

    /// First phase of the PSM check membership. Gets the query params needed for
    /// the second phase.
    fn check_membership_oprf(&mut self);

    /// Handles the response from the OPRF request.
    fn on_check_membership_oprf_complete(&mut self, response_body: Option<Vec<u8>>);

    /// Second phase of the PSM check membership. Gets whether the queried elements
    /// are in the set.
    fn check_membership_query(&mut self, oprf_response: &PrivateMembershipRlweOprfResponse);

    /// Handles the response from the query request.
    fn on_check_membership_query_complete(&mut self, response_body: Option<Vec<u8>>);

    /// Imports the data to the Fresnel and PSM database backend.
    fn check_in(&mut self);

    /// Handles the response from the check-in request.
    fn on_check_in_complete(&mut self, response_body: Option<Vec<u8>>);

    /// Retrieves the last known ping timestamp for the use case from local state.
    fn get_last_ping_timestamp(&mut self) -> Time;

    /// Sets the last ping timestamp in local state. It decides when the next ping
    /// is sent.
    fn set_last_ping_timestamp(&mut self, ts: Time);

    /// Gets all the identifiers that the use case may query PSM for.
    fn get_psm_identifiers_to_query(&mut self) -> Vec<RlwePlaintextId>;

    /// Creates the import request body that is sent to Fresnel. Any dimension that
    /// is sent needs privacy approval.
    fn generate_import_request_body(&mut self) -> Option<FresnelImportDataRequest>;

    /// The parameters that were passed to the use case.
    fn get_params(&self) -> &UseCaseParameters<'a, L>;

    /// The network traffic annotation of the check membership request.
    fn get_check_membership_traffic_tag(&self) -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("report_check_membership"),
            CHECK_MEMBERSHIP_ANNOTATION,
        )
    }

    /// The network traffic annotation of the check in request.
    fn get_check_in_traffic_tag(&self) -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("report_check_in"),
            CHECK_IN_ANNOTATION,
        )
    }
}
