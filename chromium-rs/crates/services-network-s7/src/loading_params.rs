// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/loading_params.{h,cc}`.
//!
//! `net::kMaxBytesToSniff` is in `net/base/mime_sniffer.h`, which no crate has.
//! Its value, 1024, was checked against that header
//! (`inline constexpr int kMaxBytesToSniff = 1024;`) and is copied here as
//! [`MAX_BYTES_TO_SNIFF`]. It is used only in a compile-time check.
//!
//! `GetDataPipeDefaultAllocationSize` has a C++ default argument. Rust has none,
//! so callers pass [`DataPipeAllocationSize::default`] where C++ omits the
//! argument.

/// `kMaxBytesToSniff` from `net/base/mime_sniffer.h`, which is not ported.
pub const MAX_BYTES_TO_SNIFF: u32 = 1024;

/// The maximal number of bytes consumed in a loading task. When there are more
/// bytes in the data pipe, they are consumed in following tasks. Too small a
/// number generates many tasks, and too large a number causes thread janks.
/// Optimized via Finch: see crbug.com/1041006.
pub const MAX_NUM_CONSUMED_BYTES_IN_TASK: usize = 1024 * 1024;

/// `network::DataPipeAllocationSize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataPipeAllocationSize {
    /// Only the default size.
    #[default]
    DefaultSizeOnly,
    /// The larger size, if the platform allows it.
    LargerSizeIfPossible,
}

/// The default Mojo ring buffer size, used to send the content body.
const DEFAULT_DATA_PIPE_ALLOCATION_SIZE: u32 = 512 * 1024;

/// The larger ring buffer size, used primarily for network::URLLoader loads.
/// Optimized via Finch: see crbug.com/1041006.
const LARGER_DATA_PIPE_ALLOCATION_SIZE: u32 = 2 * 1024 * 1024;

// The smallest buffer size must be larger than the maximum MIME sniffing chunk
// size. This is assumed in several places in content/browser/loader.
const _: () = assert!(DEFAULT_DATA_PIPE_ALLOCATION_SIZE < LARGER_DATA_PIPE_ALLOCATION_SIZE);
const _: () = assert!(
    DEFAULT_DATA_PIPE_ALLOCATION_SIZE >= MAX_BYTES_TO_SNIFF,
    "Smallest data pipe size must be at least as large as a MIME-type sniffing buffer."
);

/// `network::GetDataPipeDefaultAllocationSize` for a build with the given
/// platform flags. `is_chromeos` is `BUILDFLAG(IS_CHROMEOS)`, and `is_32_bits`
/// is `defined(ARCH_CPU_32_BITS)`.
///
/// On ChromeOS and on 32-bit architectures the larger size is never used: the
/// default size is always returned.
pub fn get_data_pipe_default_allocation_size_for_platform(
    option: DataPipeAllocationSize,
    is_chromeos: bool,
    is_32_bits: bool,
) -> u32 {
    if is_chromeos || is_32_bits {
        // ChromeOS has a much higher OOM crash rate with the larger size
        // (crbug.com/1306998). On 32-bit architectures, address space and its
        // fragmentation are both concerns (crbug/385632154).
        return DEFAULT_DATA_PIPE_ALLOCATION_SIZE;
    }
    match option {
        DataPipeAllocationSize::DefaultSizeOnly => DEFAULT_DATA_PIPE_ALLOCATION_SIZE,
        DataPipeAllocationSize::LargerSizeIfPossible => LARGER_DATA_PIPE_ALLOCATION_SIZE,
    }
}

/// `network::GetDataPipeDefaultAllocationSize` for the Linux build: not
/// ChromeOS, and the pointer width of the target.
pub fn get_data_pipe_default_allocation_size(option: DataPipeAllocationSize) -> u32 {
    get_data_pipe_default_allocation_size_for_platform(
        option,
        false,
        cfg!(target_pointer_width = "32"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_larger_sizes() {
        assert_eq!(
            get_data_pipe_default_allocation_size_for_platform(
                DataPipeAllocationSize::DefaultSizeOnly,
                false,
                false
            ),
            512 * 1024
        );
        assert_eq!(
            get_data_pipe_default_allocation_size_for_platform(
                DataPipeAllocationSize::LargerSizeIfPossible,
                false,
                false
            ),
            2 * 1024 * 1024
        );
    }

    #[test]
    fn chromeos_and_32_bit_use_default_size() {
        for is_chromeos in [false, true] {
            for is_32_bits in [false, true] {
                if !is_chromeos && !is_32_bits {
                    continue;
                }
                assert_eq!(
                    get_data_pipe_default_allocation_size_for_platform(
                        DataPipeAllocationSize::LargerSizeIfPossible,
                        is_chromeos,
                        is_32_bits
                    ),
                    512 * 1024
                );
            }
        }
    }

    #[test]
    fn constants() {
        assert_eq!(MAX_NUM_CONSUMED_BYTES_IN_TASK, 1024 * 1024);
        assert_eq!(MAX_BYTES_TO_SNIFF, 1024);
        assert_eq!(
            DataPipeAllocationSize::default(),
            DataPipeAllocationSize::DefaultSizeOnly
        );
    }
}
