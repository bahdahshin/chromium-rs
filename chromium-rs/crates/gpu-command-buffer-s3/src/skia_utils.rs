// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/skia_utils.h` and `.cc`, in `gpu::raster`.
//!
//! Dumps the memory of a Skia GPU context to a process memory dump. Skia and
//! tracing are not in the workspace, so the parts they provide are traits that
//! the caller supplies: `GrDirectContext`, `SkTraceMemoryDump` (the callbacks
//! that Skia calls) and `ProcessMemoryDump` with its allocator dumps.

use gpu_command_buffer_client_s1::shared_image_trace_utils::MemoryAllocatorDumpGuid;
use ui_gl_s2::trace_util::{
    get_gl_buffer_guid_for_tracing, get_gl_renderbuffer_guid_for_tracing,
    get_gl_texture_client_guid_for_tracing, get_gl_texture_raster_guid_for_tracing,
};

/// `base::trace_event::MemoryAllocatorDump::kNameSize`.
const NAME_SIZE: &str = "size";
/// `base::trace_event::MemoryAllocatorDump::kUnitsBytes`.
const UNITS_BYTES: &str = "bytes";

/// `SkTraceMemoryDump::LevelOfDetail`, with the one value that is used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelOfDetail {
    /// `kObjectsBreakdowns_LevelOfDetail`.
    ObjectsBreakdowns,
}

/// `SkTraceMemoryDump`: the callbacks that Skia calls while it dumps its
/// memory. `SkiaGpuTraceMemoryDump` implements them.
pub trait SkTraceMemoryDump {
    /// `dumpNumericValue(dump_name, value_name, units, value)`.
    fn dump_numeric_value(&mut self, dump_name: &str, value_name: &str, units: &str, value: u64);

    /// `dumpStringValue(dump_name, value_name, value)`.
    fn dump_string_value(&mut self, dump_name: &str, value_name: &str, value: &str);

    /// `setMemoryBacking(dump_name, backing_type, backing_object_id)`.
    fn set_memory_backing(&mut self, dump_name: &str, backing_type: &str, backing_object_id: &str);

    /// `setDiscardableMemoryBacking(dump_name, discardable_memory_object)`. The
    /// discardable memory object of Skia is not ported, since this is never
    /// called.
    fn set_discardable_memory_backing(&mut self, dump_name: &str);

    /// `getRequestedDetails()`.
    fn get_requested_details(&self) -> LevelOfDetail;

    /// `shouldDumpWrappedObjects()`.
    fn should_dump_wrapped_objects(&self) -> bool;
}

/// `GrDirectContext`: the part of Skia's Ganesh context that is dumped.
pub trait GrDirectContext {
    /// `dumpMemoryStatistics(dump)`.
    fn dump_memory_statistics(&self, dump: &mut dyn SkTraceMemoryDump);

    /// `getResourceCacheUsage(nullptr, &size)`: the size in bytes of the
    /// resource cache.
    fn resource_cache_usage_bytes(&self) -> usize;
}

/// `base::trace_event::MemoryAllocatorDump`: the part that is used here.
pub trait MemoryAllocatorDump {
    /// `AddScalar(name, units, value)`.
    fn add_scalar(&mut self, name: &str, units: &str, value: u64);

    /// `AddString(name, units, value)`.
    fn add_string(&mut self, name: &str, units: &str, value: &str);

    /// `guid()`.
    fn guid(&self) -> MemoryAllocatorDumpGuid;
}

/// `base::trace_event::ProcessMemoryDump`: the part that is used here.
pub trait ProcessMemoryDump {
    /// `GetAllocatorDump(name)`, or `CreateAllocatorDump(name)` if there is no
    /// such dump. This is the `GetOrCreateAllocatorDump` helper of the C++.
    fn get_or_create_allocator_dump(&mut self, name: &str) -> &mut dyn MemoryAllocatorDump;

    /// `CreateAllocatorDump(name)`.
    fn create_allocator_dump(&mut self, name: &str) -> &mut dyn MemoryAllocatorDump;

    /// `CreateSharedGlobalAllocatorDump(guid)`.
    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid);

    /// `AddOwnershipEdge(source, target, importance)`.
    fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    );

    /// `MemoryDumpManager::GetInstance()->GetTracingProcessId()`, which the
    /// C++ reads from the global manager.
    fn tracing_process_id(&self) -> u64;
}

/// Parses like `base::StringToUint`, best effort: returns the value and whether
/// the whole string was a number.
///
/// Leading whitespace (`base::IsAsciiWhitespace`) is skipped, but it makes the
/// result false. A `-` gives 0. A `+` before the digits is accepted. Trailing
/// characters are not an error for the value, but they make the result false.
/// Overflow gives the maximum value. No digit gives 0.
fn string_to_uint_best_effort(text: &str) -> (u32, bool) {
    // The characters of `base::kWhitespaceASCII`: tab, line feed, vertical tab,
    // form feed, carriage return and space.
    let is_whitespace = |b: &u8| matches!(*b, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' ');
    let bytes = text.as_bytes();
    let leading = bytes.iter().take_while(|b| is_whitespace(b)).count();
    let mut rest = bytes.get(leading..).unwrap_or_default();
    if rest.first() == Some(&b'-') {
        return (0, false);
    }
    if let Some((b'+', tail)) = rest.split_first() {
        rest = tail;
    }
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let mut value: u32 = 0;
    let mut overflow = false;
    for byte in rest.iter().take(digits) {
        let digit = u32::from(byte - b'0');
        match value.checked_mul(10).and_then(|v| v.checked_add(digit)) {
            Some(next) => value = next,
            None => {
                overflow = true;
                break;
            }
        }
    }
    if overflow {
        return (u32::MAX, false);
    }
    let whole = leading == 0 && digits > 0 && digits == rest.len();
    (value, whole)
}

/// `SkiaGpuTraceMemoryDump`: implements the Skia callbacks with the allocator
/// dumps of one `ProcessMemoryDump`. It is used only inside one
/// `OnMemoryDump` call.
struct SkiaGpuTraceMemoryDump<'a> {
    pmd: &'a mut dyn ProcessMemoryDump,
    share_group_tracing_guid: Option<u64>,
    tracing_process_id: u64,
}

impl<'a> SkiaGpuTraceMemoryDump<'a> {
    /// `SkiaGpuTraceMemoryDump(pmd, share_group_tracing_guid)`.
    fn new(pmd: &'a mut dyn ProcessMemoryDump, share_group_tracing_guid: Option<u64>) -> Self {
        let tracing_process_id = pmd.tracing_process_id();
        Self {
            pmd,
            share_group_tracing_guid,
            tracing_process_id,
        }
    }
}

impl SkTraceMemoryDump for SkiaGpuTraceMemoryDump<'_> {
    fn dump_numeric_value(&mut self, dump_name: &str, value_name: &str, units: &str, value: u64) {
        let dump = self.pmd.get_or_create_allocator_dump(dump_name);
        dump.add_scalar(value_name, units, value);
    }

    fn dump_string_value(&mut self, dump_name: &str, value_name: &str, value: &str) {
        let dump = self.pmd.get_or_create_allocator_dump(dump_name);
        dump.add_string(value_name, "", value);
    }

    fn set_memory_backing(&mut self, dump_name: &str, backing_type: &str, backing_object_id: &str) {
        // For uniformity, Skia gives this value as a string. Convert it back to
        // a uint32_t. The C++ ignores whether the parse succeeded, and so does
        // this.
        let (gl_id, _) = string_to_uint_best_effort(backing_object_id);

        const GL_TEXTURE_BACKING_TYPE: &str = "gl_texture";
        const GL_BUFFER_BACKING_TYPE: &str = "gl_buffer";
        const GL_RENDERBUFFER_BACKING_TYPE: &str = "gl_renderbuffer";

        // Populated in the branches below. An empty GUID is 0.
        let mut guid = MemoryAllocatorDumpGuid::default();
        if let Some(share_group_tracing_guid) = self.share_group_tracing_guid {
            // With a share group GUID, this is a render process. It creates
            // client texture GUIDs for aliasing with the GPU process.
            if backing_type == GL_TEXTURE_BACKING_TYPE {
                guid = get_gl_texture_client_guid_for_tracing(share_group_tracing_guid, gl_id);
            } else if backing_type == GL_BUFFER_BACKING_TYPE {
                guid = get_gl_buffer_guid_for_tracing(self.tracing_process_id, gl_id);
            } else if backing_type == GL_RENDERBUFFER_BACKING_TYPE {
                guid = get_gl_renderbuffer_guid_for_tracing(self.tracing_process_id, gl_id);
            }
        } else {
            // Without a share group GUID, this is the GPU process, used for
            // OOP-R. It creates raster dumps for aliasing with the transfer
            // cache. This is currently only needed for textures, not buffers
            // or renderbuffers.
            if backing_type == GL_TEXTURE_BACKING_TYPE {
                guid = get_gl_texture_raster_guid_for_tracing(gl_id);
            }
        }

        if guid.value() != 0 {
            self.pmd.create_shared_global_allocator_dump(guid);
            let dump_guid = self.pmd.get_or_create_allocator_dump(dump_name).guid();
            const IMPORTANCE: i32 = 2;
            self.pmd.add_ownership_edge(dump_guid, guid, IMPORTANCE);
        }
    }

    fn set_discardable_memory_backing(&mut self, _dump_name: &str) {
        // We don't use this class for dumping discardable memory.
        panic!("NOTREACHED: SkiaGpuTraceMemoryDump does not dump discardable memory");
    }

    fn get_requested_details(&self) -> LevelOfDetail {
        // The C++ notes that light dumps, with MemoryDumpArgs, are wanted when
        // requested (crbug.com/499731). Until then, the full breakdown is used.
        LevelOfDetail::ObjectsBreakdowns
    }

    fn should_dump_wrapped_objects(&self) -> bool {
        // Chrome already dumps objects it imports into Skia. Avoid duplicate
        // dumps by asking Skia not to dump them.
        false
    }
}

/// `gpu::raster::DumpGrMemoryStatistics(context, pmd, tracing_guid)`: dumps the
/// memory of `context` to `pmd`. `tracing_guid` links the resources that are
/// shared across processes.
pub fn dump_gr_memory_statistics(
    context: &dyn GrDirectContext,
    pmd: &mut dyn ProcessMemoryDump,
    tracing_guid: Option<u64>,
) {
    let mut trace_memory_dump = SkiaGpuTraceMemoryDump::new(pmd, tracing_guid);
    context.dump_memory_statistics(&mut trace_memory_dump);
}

/// `gpu::raster::DumpBackgroundGrMemoryStatistics(context, pmd)`: dumps a single
/// entry with the total cache usage of `context`. Designed for background dumps.
pub fn dump_background_gr_memory_statistics(
    context: &dyn GrDirectContext,
    pmd: &mut dyn ProcessMemoryDump,
) {
    let skia_gr_cache_size = context.resource_cache_usage_bytes();
    // The address of the context, as the C++ prints the pointer.
    let address = std::ptr::from_ref(context).cast::<()>() as usize;
    let dump_name = format!("skia/gpu_resources/context_0x{address:X}");
    let dump = pmd.create_allocator_dump(&dump_name);
    dump.add_scalar(NAME_SIZE, UNITS_BYTES, skia_gr_cache_size as u64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_effort_uint_parse() {
        assert_eq!(string_to_uint_best_effort("42"), (42, true));
        assert_eq!(string_to_uint_best_effort("  7"), (7, false));
        assert_eq!(string_to_uint_best_effort("12x"), (12, false));
        assert_eq!(string_to_uint_best_effort("x"), (0, false));
        assert_eq!(string_to_uint_best_effort(""), (0, false));
        assert_eq!(string_to_uint_best_effort("4294967296"), (u32::MAX, false));
    }

    #[test]
    fn best_effort_uint_parse_follows_string_to_uint() {
        // A plus sign is accepted, as in `StringToUint`.
        assert_eq!(string_to_uint_best_effort("+42"), (42, true));
        assert_eq!(string_to_uint_best_effort("+"), (0, false));
        assert_eq!(string_to_uint_best_effort("+ 5"), (0, false));
        // A minus sign gives 0 for an unsigned number.
        assert_eq!(string_to_uint_best_effort("-5"), (0, false));
        // The vertical tab is whitespace too, and it makes the result false.
        assert_eq!(string_to_uint_best_effort("\u{0b}7"), (7, false));
        assert_eq!(string_to_uint_best_effort("+4294967296"), (u32::MAX, false));
    }
}
