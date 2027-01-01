// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/result_codes.h` and `result_codes.cc`.
//!
//! The codes are the values that the browser process uses for the exit of a
//! child process. [`CrashExitCodeToString`] gives the name of an exit code.

/// `ResultCode`: the exit codes of a process that the browser sets itself.
///
/// The values are frozen. `RESULT_CODE_LAST_CODE` is [`ResultCode::LAST_CODE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ResultCode {
    /// `RESULT_CODE_NORMAL_EXIT`.
    NormalExit = 0,
    /// `RESULT_CODE_KILLED`: the process was killed by the user or the system.
    Killed = 1,
    /// `RESULT_CODE_HUNG`: the process hung.
    Hung = 2,
    /// `RESULT_CODE_KILLED_BAD_MESSAGE`: a bad message terminated the process.
    KilledBadMessage = 3,
    /// `RESULT_CODE_GPU_DEAD_ON_ARRIVAL`: the GPU process exited because its
    /// initialization failed.
    GpuDeadOnArrival = 4,
}

impl ResultCode {
    /// `RESULT_CODE_LAST_CODE`: the last return code (the end of the list).
    pub const LAST_CODE: i32 = 5;
}

// The C++ asserts that the frozen values match, and that
// `base::Process::kResultCodeKilledBadMessage` (base/process/process.h, a
// value of 3) is the same as `RESULT_CODE_KILLED_BAD_MESSAGE`.
const _: () = assert!(ResultCode::KilledBadMessage as i32 == 3);
const _: () = assert!(ResultCode::LAST_CODE == 5);

/// `CrashExitCodeToString`: the name of an exit code of a crashed or killed
/// process, such as `"SIGSEGV"` or `"STATUS_ACCESS_VIOLATION"`.
///
/// The absolute value of the code is looked up, so that `-1` gives the same
/// name as `1`. The absolute value is computed in 64 bits, so the most
/// negative `i32` takes the default branch. A code that is not in the table is
/// written as a decimal number if it is in `0..65536`, and otherwise as eight
/// hexadecimal digits of its sign-extended 64-bit value, as on LP64 systems.
pub fn crash_exit_code_to_string(exit_code: i32) -> String {
    let name = match i64::from(exit_code).abs() {
        1 => "RESULT_CODE_KILLED",
        2 => "RESULT_CODE_HUNG",
        3 => "RESULT_CODE_KILLED_BAD_MESSAGE",
        7 => "RESULT_CODE_MISSING_DATA",
        13 => "RESULT_CODE_UNSUPPORTED_PARAM",
        14 => "RESULT_CODE_IMPORTER_HUNG",
        16 => "RESULT_CODE_NORMAL_EXIT_EXP1",
        17 => "RESULT_CODE_NORMAL_EXIT_EXP2",
        18 => "RESULT_CODE_NORMAL_EXIT_EXP3",
        19 => "RESULT_CODE_NORMAL_EXIT_EXP4",
        20 => "RESULT_CODE_NORMAL_EXIT_CANCEL",
        21 => "RESULT_CODE_PROFILE_IN_USE",
        22 => "RESULT_CODE_PACK_EXTENSION_ERROR",
        23 => "RESULT_CODE_UNINSTALL_EXTENSION_ERROR",
        24 => "RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED",
        26 => "RESULT_CODE_INSTALL_FROM_WEBSTORE_ERROR_2",
        28 => "RESULT_CODE_EULA_REFUSED",
        29 => "RESULT_CODE_SXS_MIGRATION_FAILED_NOT_USED",
        30 => "RESULT_CODE_ACTION_DISALLOWED_BY_POLICY",
        31 => "RESULT_CODE_INVALID_SANDBOX_STATE",
        32 => "RESULT_CODE_CLOUD_POLICY_ENROLLMENT_FAILED",
        33 => "RESULT_CODE_DOWNGRADE_AND_RELAUNCH",
        34 => "RESULT_CODE_GPU_EXIT_ON_CONTEXT_LOST",
        131 => "SIGQUIT",
        132 => "SIGILL",
        133 => "SIGTRAP",
        134 => "SIGABRT",
        135 => "SIGBUS (7)",
        136 => "SIGFPE",
        137 => "SIGKILL",
        138 => "SIGBUS (10)",
        139 => "SIGSEGV",
        140 => "SIGSYS",
        258 => "WAIT_TIMEOUT",
        7006 => "SBOX_FATAL_INTEGRITY",
        7007 => "SBOX_FATAL_DROPTOKEN",
        7008 => "SBOX_FATAL_FLUSHANDLES",
        7009 => "SBOX_FATAL_CACHEDISABLE",
        7010 => "SBOX_FATAL_CLOSEHANDLES",
        7011 => "SBOX_FATAL_MITIGATION",
        7012 => "SBOX_FATAL_MEMORY_EXCEEDED",
        7013 => "SBOX_FATAL_WARMUP",
        7014 => "SBOX_FATAL_BROKER_SHUTDOWN_HUNG",
        36861 => "Crashpad_NotConnectedToHandler",
        36862 => "Crashpad_FailedToCaptureProcess",
        36863 => "Crashpad_HandlerDidNotRespond",
        85436397 => "Crashpad_SimulatedCrash",
        529697949 => "CPP_EH_EXCEPTION",
        533692099 => "STATUS_GUARD_PAGE_VIOLATION",
        536870904 => "Out of Memory",
        1066598273 => "FACILITY_VISUALCPP/ERROR_PROC_NOT_FOUND",
        1066598274 => "FACILITY_VISUALCPP/ERROR_MOD_NOT_FOUND",
        1073740760 => "STATUS_INVALID_IMAGE_HASH",
        1073740791 => "STATUS_STACK_BUFFER_OVERRUN",
        1073740940 => "STATUS_HEAP_CORRUPTION",
        1073741502 => "STATUS_DLL_INIT_FAILED",
        1073741510 => "STATUS_CONTROL_C_EXIT",
        1073741515 => "STATUS_DLL_NOT_FOUND",
        1073741571 => "STATUS_STACK_OVERFLOW",
        1073741659 => "STATUS_BAD_IMPERSONATION_LEVEL",
        1073741674 => "STATUS_PRIVILEGED_INSTRUCTION",
        1073741675 => "STATUS_INTEGER_OVERFLOW",
        1073741676 => "STATUS_INTEGER_DIVIDE_BY_ZERO",
        1073741677 => "STATUS_FLOAT_UNDERFLOW",
        1073741678 => "STATUS_FLOAT_STACK_CHECK",
        1073741679 => "STATUS_FLOAT_OVERFLOW",
        1073741680 => "STATUS_FLOAT_INVALID_OPERATION",
        1073741681 => "STATUS_FLOAT_INEXACT_RESULT",
        1073741682 => "STATUS_FLOAT_DIVIDE_BY_ZERO",
        1073741683 => "STATUS_FLOAT_DENORMAL_OPERAND",
        1073741684 => "STATUS_ARRAY_BOUNDS_EXCEEDED",
        1073741783 => "STATUS_INVALID_UNWIND_TARGET",
        1073741786 => "STATUS_INVALID_DISPOSITION",
        1073741787 => "STATUS_NONCONTINUABLE_EXCEPTION",
        1073741790 => "STATUS_ACCESS_DENIED",
        1073741794 => "STATUS_INVALID_LOCK_SEQUENCE",
        1073741795 => "STATUS_ILLEGAL_INSTRUCTION",
        1073741800 => "STATUS_CONFLICTING_ADDRESSES",
        1073741801 => "STATUS_NO_MEMORY",
        1073741811 => "STATUS_INVALID_PARAMETER",
        1073741816 => "STATUS_INVALID_HANDLE",
        1073741818 => "STATUS_IN_PAGE_ERROR",
        1073741819 => "STATUS_ACCESS_VIOLATION",
        1073741829 => "STATUS_SEGMENT_NOTIFICATION",
        1073741845 => "STATUS_FATAL_APP_EXIT",
        1072103400 => "STATUS_CURRENT_TRANSACTION_NOT_VALID",
        1072365548 => "STATUS_SXS_CORRUPT_ACTIVATION_STACK",
        1072365552 => "STATUS_SXS_INVALID_DEACTIVATION",
        1072365566 => "STATUS_SXS_CANT_GEN_ACTCTX",
        1073739514 => "STATUS_VIRUS_INFECTED",
        1073740004 => "STATUS_INVALID_THREAD",
        1073740016 => "STATUS_CALLBACK_RETURNED_WHILE_IMPERSONATING",
        1073740022 => "STATUS_THREADPOOL_HANDLE_EXCEPTION",
        1073740767 => "STATUS_VERIFIER_STOP",
        1073740768 => "STATUS_ASSERTION_FAILURE",
        1073740771 => "STATUS_FATAL_USER_CALLBACK_EXCEPTION",
        1073740777 => "STATUS_INVALID_CRUNTIME_PARAMETER",
        1073740782 => "STATUS_DELAY_LOAD_FAILED",
        1073740959 => "STATUS_ACCESS_DISABLED_BY_POLICY_DEFAULT",
        1073741131 => "STATUS_FLOAT_MULTIPLE_TRAPS",
        1073741132 => "STATUS_FLOAT_MULTIPLE_FAULTS",
        1073741205 => "STATUS_DLL_INIT_FAILED_LOGOFF",
        1073741212 => "STATUS_RESOURCE_NOT_OWNED",
        1073741431 => "STATUS_TOO_LATE",
        1073741511 => "STATUS_ENTRYPOINT_NOT_FOUND",
        1073741523 => "STATUS_COMMITMENT_LIMIT",
        1073741558 => "STATUS_PROCESS_IS_TERMINATING",
        1073741569 => "STATUS_BAD_FUNCTION_TABLE",
        1073741581 => "STATUS_INVALID_PARAMETER_5",
        1073741595 => "STATUS_INTERNAL_ERROR",
        1073741662 => "STATUS_MEDIA_WRITE_PROTECTED",
        1073741670 => "STATUS_INSUFFICIENT_RESOURCES",
        1073741701 => "STATUS_INVALID_IMAGE_FORMAT",
        1073741738 => "STATUS_DELETE_PENDING",
        1073741744 => "STATUS_EA_TOO_LARGE",
        1073741749 => "STATUS_THREAD_IS_TERMINATING",
        1073741756 => "STATUS_QUOTA_EXCEEDED",
        1073741757 => "STATUS_SHARING_VIOLATION",
        1073741766 => "STATUS_OBJECT_PATH_NOT_FOUND",
        1073741772 => "STATUS_OBJECT_NAME_NOT_FOUND",
        1073741784 => "STATUS_BAD_STACK",
        1073741785 => "STATUS_UNWIND",
        1073741788 => "STATUS_OBJECT_TYPE_MISMATCH",
        1073741796 => "STATUS_INVALID_SYSTEM_SERVICE",
        1073741820 => "STATUS_INFO_LENGTH_MISMATCH",
        1073741822 => "STATUS_NOT_IMPLEMENTED",
        1073741823 => "STATUS_UNSUCCESSFUL",
        2147483644 => "STATUS_SINGLE_STEP",
        2147483645 => "STATUS_BREAKPOINT",
        2147483646 => "STATUS_DATATYPE_MISALIGNMENT",
        _ => {
            return if (0..65536).contains(&exit_code) {
                exit_code.to_string()
            } else {
                format!("0x{:08X}", exit_code as i64 as u64)
            };
        }
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_code_values_are_frozen() {
        assert_eq!(ResultCode::NormalExit as i32, 0);
        assert_eq!(ResultCode::GpuDeadOnArrival as i32, 4);
        assert_eq!(ResultCode::KilledBadMessage as i32, 3);
        assert_eq!(ResultCode::LAST_CODE, 5);
    }

    #[test]
    fn signed_codes_use_their_absolute_value() {
        assert_eq!(crash_exit_code_to_string(1), "RESULT_CODE_KILLED");
        assert_eq!(crash_exit_code_to_string(-1), "RESULT_CODE_KILLED");
        assert_eq!(crash_exit_code_to_string(-134), "SIGABRT");
        assert_eq!(crash_exit_code_to_string(-2), "RESULT_CODE_HUNG");
    }

    #[test]
    fn named_codes_from_each_range() {
        assert_eq!(
            crash_exit_code_to_string(3),
            "RESULT_CODE_KILLED_BAD_MESSAGE"
        );
        assert_eq!(crash_exit_code_to_string(7), "RESULT_CODE_MISSING_DATA");
        assert_eq!(
            crash_exit_code_to_string(34),
            "RESULT_CODE_GPU_EXIT_ON_CONTEXT_LOST"
        );
        assert_eq!(crash_exit_code_to_string(131), "SIGQUIT");
        assert_eq!(crash_exit_code_to_string(139), "SIGSEGV");
        assert_eq!(crash_exit_code_to_string(258), "WAIT_TIMEOUT");
        assert_eq!(
            crash_exit_code_to_string(7014),
            "SBOX_FATAL_BROKER_SHUTDOWN_HUNG"
        );
        assert_eq!(
            crash_exit_code_to_string(36861),
            "Crashpad_NotConnectedToHandler"
        );
        assert_eq!(
            crash_exit_code_to_string(85436397),
            "Crashpad_SimulatedCrash"
        );
        assert_eq!(crash_exit_code_to_string(536870904), "Out of Memory");
        assert_eq!(
            crash_exit_code_to_string(1073741819),
            "STATUS_ACCESS_VIOLATION"
        );
        assert_eq!(crash_exit_code_to_string(1073741823), "STATUS_UNSUCCESSFUL");
        assert_eq!(
            crash_exit_code_to_string(2147483646),
            "STATUS_DATATYPE_MISALIGNMENT"
        );
    }

    #[test]
    fn codes_without_a_name_are_decimal_below_65536() {
        // Codes 8 to 12 are left out of the table, as in the C++.
        assert_eq!(crash_exit_code_to_string(0), "0");
        assert_eq!(crash_exit_code_to_string(8), "8");
        assert_eq!(crash_exit_code_to_string(15), "15");
        assert_eq!(crash_exit_code_to_string(100), "100");
        assert_eq!(crash_exit_code_to_string(-100), "0xFFFFFFFFFFFFFF9C");
        assert_eq!(crash_exit_code_to_string(65535), "65535");
    }

    #[test]
    fn codes_without_a_name_are_hex_from_65536_on() {
        assert_eq!(crash_exit_code_to_string(65536), "0x00010000");
        assert_eq!(crash_exit_code_to_string(-65536), "0xFFFFFFFFFFFF0000");
        assert_eq!(crash_exit_code_to_string(i32::MIN), "0xFFFFFFFF80000000");
        // The absolute value of -2147483647 is not a name, and the code is
        // negative, so it is written as the sign-extended value.
        assert_eq!(crash_exit_code_to_string(-2147483647), "0xFFFFFFFF80000001");
    }
}
