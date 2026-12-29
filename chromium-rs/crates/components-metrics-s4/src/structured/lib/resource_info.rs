//! Port of `components/metrics/structured/lib/resource_info.{h,cc}`.

/// `metrics::structured::ResourceInfo`: the current usage and limits of a
/// resource, such as disk space or memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceInfo {
    pub used_size_bytes: u64,
    pub max_size_bytes: u64,
}

impl ResourceInfo {
    /// `ResourceInfo(uint64_t max_size_bytes)`.
    pub fn new(max_size_bytes: u64) -> Self {
        Self {
            used_size_bytes: 0,
            max_size_bytes,
        }
    }

    /// `HasRoom`: checks whether `self` can accommodate `size_bytes`. Sums
    /// wrap, as the unsigned C++ sums do.
    pub fn has_room(&self, size_bytes: u64) -> bool {
        self.used_size_bytes.wrapping_add(size_bytes) <= self.max_size_bytes
    }

    /// `Consume`: increases the used space by `size_bytes`. Returns false if
    /// the used space is now over the maximum. Sums wrap, as in C++.
    pub fn consume(&mut self, size_bytes: u64) -> bool {
        self.used_size_bytes = self.used_size_bytes.wrapping_add(size_bytes);
        self.used_size_bytes <= self.max_size_bytes
    }
}
