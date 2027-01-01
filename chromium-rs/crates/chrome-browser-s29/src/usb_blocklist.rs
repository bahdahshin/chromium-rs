// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/usb/usb_blocklist.{h,cc}`.
//!
//! The C++ singleton (`UsbBlocklist::Get()`) is a thread-local here: see
//! [`with_singleton`]. The feature list that `base::GetFieldTrialParam...`
//! reads is passed in, because this crate has no global feature list.

use std::cell::RefCell;
use std::cmp::Ordering;

use chromium_base::feature::FeatureList;
use chromium_base::strings::trim_ascii_whitespace;
use services_webnn_s1::device_features::WEB_USB_BLOCKLIST;

/// The name of the feature parameter that adds entries to the blocklist.
const BLOCKLIST_ADDITIONS_PARAM: &str = "blocklist_additions";

/// `kMaxVersion`: matches every device version.
const MAX_VERSION: u16 = 0xffff;

/// An entry in the blocklist. Represents a device that should not be
/// accessible using WebUSB.
///
/// The field order is the order of `CompareEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entry {
    /// Matched against the idVendor field of the USB Device Descriptor.
    pub vendor_id: u16,
    /// Matched against the idProduct field of the USB Device Descriptor.
    pub product_id: u16,
    /// Compared against the bcdDevice field of the USB Device Descriptor. Any
    /// value less than or equal to this will be considered a match.
    pub max_version: u16,
}

/// `CompareEntry()`: orders entries by vendor ID, then product ID, then
/// maximum version.
pub fn compare_entry(a: &Entry, b: &Entry) -> Ordering {
    (a.vendor_id, a.product_id, a.max_version).cmp(&(b.vendor_id, b.product_id, b.max_version))
}

/// `kStaticEntries`: sorted by [`compare_entry`], as the constructor checks.
const STATIC_ENTRIES: &[Entry] = &[
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0850,
        max_version: MAX_VERSION,
    }, // KEY-ID
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0852,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0853,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0854,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0856,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0858,
        max_version: MAX_VERSION,
    }, // Feitian USB+NFC
    Entry {
        vendor_id: 0x096e,
        product_id: 0x085a,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x085b,
        max_version: MAX_VERSION,
    }, // Feitian
    Entry {
        vendor_id: 0x096e,
        product_id: 0x0880,
        max_version: MAX_VERSION,
    }, // HyperFIDO
    Entry {
        vendor_id: 0x09c3,
        product_id: 0x0023,
        max_version: MAX_VERSION,
    }, // HID Global BlueTrust Token
    // Yubikey devices. https://crbug.com/40090685
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0010,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0018,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0030,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0110,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0111,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0112,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0113,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0114,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0115,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0116,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0120,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0200,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0211,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0401,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0402,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0403,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0404,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0405,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0406,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0407,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x1050,
        product_id: 0x0410,
        max_version: MAX_VERSION,
    },
    Entry {
        vendor_id: 0x10c4,
        product_id: 0x8acf,
        max_version: MAX_VERSION,
    }, // U2F Zero
    Entry {
        vendor_id: 0x1209,
        product_id: 0xf1d2,
        max_version: MAX_VERSION,
    }, // RS-Key
    Entry {
        vendor_id: 0x18d1,
        product_id: 0x5026,
        max_version: MAX_VERSION,
    }, // Titan
    Entry {
        vendor_id: 0x1a44,
        product_id: 0x00bb,
        max_version: MAX_VERSION,
    }, // VASCO
    Entry {
        vendor_id: 0x1d50,
        product_id: 0x60fc,
        max_version: MAX_VERSION,
    }, // OnlyKey
    Entry {
        vendor_id: 0x1e0d,
        product_id: 0xf1ae,
        max_version: MAX_VERSION,
    }, // Keydo AES
    Entry {
        vendor_id: 0x1e0d,
        product_id: 0xf1d0,
        max_version: MAX_VERSION,
    }, // Neowave Keydo
    Entry {
        vendor_id: 0x1ea8,
        product_id: 0xf025,
        max_version: MAX_VERSION,
    }, // Thetis
    Entry {
        vendor_id: 0x20a0,
        product_id: 0x4287,
        max_version: MAX_VERSION,
    }, // Nitrokey
    Entry {
        vendor_id: 0x24dc,
        product_id: 0x0101,
        max_version: MAX_VERSION,
    }, // JaCarta
    Entry {
        vendor_id: 0x2581,
        product_id: 0xf1d0,
        max_version: MAX_VERSION,
    }, // Happlink
    Entry {
        vendor_id: 0x2abe,
        product_id: 0x1002,
        max_version: MAX_VERSION,
    }, // Bluink
    Entry {
        vendor_id: 0x2ccf,
        product_id: 0x0880,
        max_version: MAX_VERSION,
    }, // Feitian USB, HyperFIDO
];

/// `UsbBlocklist`: the devices that WebUSB does not offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbBlocklist {
    /// Set of blocklist entries, sorted.
    dynamic_entries: Vec<Entry>,
}

thread_local! {
    static SINGLETON: RefCell<Option<UsbBlocklist>> = const { RefCell::new(None) };
}

/// `UsbBlocklist::Get()`: runs `f` on the blocklist of this thread. The
/// blocklist is created from `features` the first time it is used on the
/// thread.
pub fn with_singleton<R>(features: &FeatureList, f: impl FnOnce(&mut UsbBlocklist) -> R) -> R {
    SINGLETON.with(|cell| {
        let mut slot = cell.borrow_mut();
        let list = slot.get_or_insert_with(|| UsbBlocklist::new(features));
        f(list)
    })
}

/// `IsHexComponent()`: exactly four hexadecimal digits.
fn is_hex_component(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|c| c.is_ascii_hexdigit())
}

/// `EntryMatches()`: binary search for an entry with the same vendor and
/// product IDs whose version is not below `entry`'s.
fn entry_matches(entries: &[Entry], entry: &Entry) -> bool {
    let index =
        entries.partition_point(|candidate| compare_entry(candidate, entry) == Ordering::Less);
    entries.get(index).is_some_and(|found| {
        found.vendor_id == entry.vendor_id && found.product_id == entry.product_id
    })
}

impl UsbBlocklist {
    /// `UsbBlocklist::UsbBlocklist()`. Reads the additions of the WebUSB
    /// blocklist feature from `features`.
    ///
    /// # Panics
    ///
    /// Panics if the static entries are not sorted (`CHECK`).
    pub fn new(features: &FeatureList) -> Self {
        assert!(
            STATIC_ENTRIES
                .windows(2)
                .all(|pair| compare_entry(&pair[1], &pair[0]) != Ordering::Less),
            "the static entries of the USB blocklist must be sorted"
        );
        let mut list = Self {
            dynamic_entries: Vec::new(),
        };
        list.populate_with_server_provided_values(features);
        list
    }

    /// `IsExcluded(const Entry&)`.
    pub fn is_excluded(&self, entry: &Entry) -> bool {
        entry_matches(STATIC_ENTRIES, entry) || entry_matches(&self.dynamic_entries, entry)
    }

    /// `IsExcluded(const device::mojom::UsbDeviceInfo&)`.
    pub fn is_excluded_device(
        &self,
        device_info: &chromium_mojom::services::device::public::mojom::usb_device::UsbDeviceInfo,
    ) -> bool {
        // The three parts are packed in one 16-bit value, as the C++ does.
        let device_version = u16::from(device_info.device_version_major) << 8
            | u16::from(device_info.device_version_minor) << 4
            | u16::from(device_info.device_version_subminor);
        self.is_excluded(&Entry {
            vendor_id: device_info.vendor_id,
            product_id: device_info.product_id,
            max_version: device_version,
        })
    }

    /// `GetDynamicEntryCountForTest()`.
    pub fn get_dynamic_entry_count_for_test(&self) -> usize {
        self.dynamic_entries.len()
    }

    /// `ResetToDefaultValuesForTest()`: clears the entries and reads them
    /// again from `features`.
    pub fn reset_to_default_values_for_test(&mut self, features: &FeatureList) {
        self.dynamic_entries.clear();
        self.populate_with_server_provided_values(features);
    }

    /// `PopulateWithServerProvidedValues()`.
    ///
    /// The variation string is a comma-separated list of
    /// `vendor_id:product_id:max_version` triples, each component written as
    /// exactly four hexadecimal digits. Invalid entries are ignored.
    fn populate_with_server_provided_values(&mut self, features: &FeatureList) {
        let blocklist_string = features
            .param(&WEB_USB_BLOCKLIST, BLOCKLIST_ADDITIONS_PARAM)
            .unwrap_or("");
        for entry in blocklist_string.split(',') {
            let entry = trim_ascii_whitespace(entry);
            if entry.is_empty() {
                continue;
            }
            // The components keep their whitespace, so that they do not match.
            let components: Vec<&str> = entry.split(':').collect();
            let [vendor, product, version] = components[..] else {
                continue;
            };
            if !is_hex_component(vendor) || !is_hex_component(product) || !is_hex_component(version)
            {
                continue;
            }
            let (Ok(vendor_id), Ok(product_id), Ok(max_version)) = (
                u16::from_str_radix(vendor, 16),
                u16::from_str_radix(product, 16),
                u16::from_str_radix(version, 16),
            ) else {
                continue;
            };
            self.dynamic_entries.push(Entry {
                vendor_id,
                product_id,
                max_version,
            });
        }
        self.dynamic_entries.sort_by(compare_entry);
    }
}

#[cfg(test)]
mod tests;
