// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/seccomp-bpf/syscall.{h,cc}`.
//!
//! The C++ code makes the system call with inline assembly. That assembly
//! puts the return address of the call at a known place, which BPF filters
//! check, and it cannot be written in safe Rust. The assembly is therefore the
//! [`SyscallBackend`] that the caller supplies. Everything around it is here:
//! the padding of the arguments, the number of the invalid system call, the
//! MIPS return convention, and the result that is written into a context.
//!
//! The value returned by a call follows the C++ convention: `-errno` on an
//! error.

use sandbox_linux_s1::seccomp_macros::{RegisterSlots, UCONTEXT};

/// `kInvalidSyscallNumber`: a number that no system call of the supported
/// architectures has.
const INVALID_SYSCALL_NUMBER: i32 = 0x351d3;

/// The system call entry point. The backend performs the system call with the
/// given number and arguments, and returns its result in the `-errno` form.
///
/// A negative `nr` is not a system call. The C++ entry point then returns the
/// address of a marker instruction, which BPF filters use to recognise the
/// call. A backend that implements that behavior must do so for `nr < 0`.
pub trait SyscallBackend {
    /// `SyscallAsm` on the architectures that pass six arguments. `args` holds
    /// the arguments in order.
    fn syscall_asm(&self, nr: i32, args: &[isize; 6]) -> isize;

    /// `Syscall::SandboxSyscallRaw` on MIPS, which takes eight arguments. It
    /// returns the value in the `v0` register, and the error status in the
    /// `a3` register, which is non-zero on an error.
    fn sandbox_syscall_raw(&self, nr: i32, args: &[isize; 8]) -> (isize, isize);
}

/// Whether the target uses the MIPS convention, in which the kernel returns a
/// positive errno and a flag in `a3`.
const MIPS_CONVENTION: bool = cfg!(any(target_arch = "mips", target_arch = "mips64"));

/// `Syscall`: the entry points to the kernel. The C++ class cannot be
/// constructed, and so the port is a type with functions.
pub struct Syscall;

impl Syscall {
    /// `Syscall::InvalidCall`: calls a system call number that is not
    /// implemented, which normally returns `-ENOSYS`.
    pub fn invalid_call<B: SyscallBackend + ?Sized>(backend: &B) -> isize {
        call_padded(backend, INVALID_SYSCALL_NUMBER, [0; 8])
    }

    /// `Syscall::Call`: makes the system call `nr` with the given arguments.
    /// The arguments that are not given are zero.
    ///
    /// The C++ overloads accept up to eight arguments. Integer and pointer
    /// arguments are converted to `isize` by the caller.
    ///
    /// # Panics
    ///
    /// Panics if more than eight arguments are given. The C++ overloads have
    /// no such form.
    pub fn call<B: SyscallBackend + ?Sized>(backend: &B, nr: i32, args: &[isize]) -> isize {
        assert!(
            args.len() <= 8,
            "a system call takes at most eight arguments"
        );
        let mut padded = [0isize; 8];
        for (slot, arg) in padded.iter_mut().zip(args) {
            *slot = *arg;
        }
        call_padded(backend, nr, padded)
    }

    /// `Syscall::PutValueInUcontext`: sets the registers of `regs`, the
    /// registers of a signal context, to match a system call that returned
    /// `ret_val`. `ret_val` follows the `Syscall::Call` convention of `-errno`
    /// on an error.
    ///
    /// The slice must be the register array of the context, laid out as
    /// `UCONTEXT` gives. Returns `false` if a register of `UCONTEXT` is outside
    /// the slice. The registers inside it are still written.
    pub fn put_value_in_ucontext(ret_val: isize, regs: &mut [u64]) -> bool {
        put_value_in_ucontext_with(ret_val, regs, &UCONTEXT, MIPS_CONVENTION)
    }
}

/// Calls the backend with eight arguments, as `Syscall::Call` does after its
/// overloads pad the arguments.
fn call_padded<B: SyscallBackend + ?Sized>(backend: &B, nr: i32, args: [isize; 8]) -> isize {
    if MIPS_CONVENTION {
        let (ret, err_status) = backend.sandbox_syscall_raw(nr, &args);
        mips_result(ret, err_status)
    } else {
        // More than six arguments are not supported on these architectures.
        debug_assert_eq!(
            args[6], 0,
            "support for system calls with more than six arguments is not added for this architecture"
        );
        debug_assert_eq!(
            args[7], 0,
            "support for system calls with more than six arguments is not added for this architecture"
        );
        backend.syscall_asm(nr, &[args[0], args[1], args[2], args[3], args[4], args[5]])
    }
}

/// The result of a MIPS system call. On an error MIPS returns a positive errno,
/// with a non-zero error status, and this gives the `-errno` of the other
/// architectures.
fn mips_result(ret: isize, err_status: isize) -> isize {
    if err_status != 0 {
        ret.wrapping_neg()
    } else {
        ret
    }
}

/// The body of `PutValueInUcontext`, with the register layout and the
/// convention given. Returns `true` when every register that is written exists
/// in `regs`.
fn put_value_in_ucontext_with(
    mut ret_val: isize,
    regs: &mut [u64],
    slots: &RegisterSlots,
    mips_convention: bool,
) -> bool {
    let mut all_written = true;
    if mips_convention {
        // The MIPS ABI puts a non-zero value in a3 on an error, and zero
        // otherwise. The value in the result register is then the positive
        // errno.
        let error_flag = if (-4095..=-1).contains(&ret_val) {
            ret_val = -ret_val;
            1
        } else {
            0
        };
        match slots.parm.get(3).and_then(|slot| regs.get_mut(*slot)) {
            Some(register) => *register = error_flag,
            None => all_written = false,
        }
    }
    match regs.get_mut(slots.result) {
        Some(register) => *register = ret_val as i64 as u64,
        None => all_written = false,
    }
    all_written
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::process;

    /// `ENOSYS` on Linux, which an unknown system call gives as `-ENOSYS`.
    const ENOSYS: isize = 38;

    /// Numbers of the fake kernel. They are only labels of the fake: the
    /// tests check which number the crate passes, and which result it returns.
    const NR_GETPID: i32 = 1001;
    const NR_DUP: i32 = 1002;
    const NR_CLOSE: i32 = 1003;
    const NR_UNAME: i32 = 1004;

    /// A fake kernel. It records every call, and it answers the system calls
    /// of the tests. An unknown number returns `-ENOSYS`, as the kernel does.
    #[derive(Default)]
    struct FakeKernel {
        calls: RefCell<Vec<(i32, Vec<isize>)>>,
        open_fds: RefCell<Vec<isize>>,
        uname_result: isize,
    }

    impl FakeKernel {
        fn record(&self, nr: i32, args: &[isize]) {
            self.calls.borrow_mut().push((nr, args.to_vec()));
        }
    }

    impl SyscallBackend for FakeKernel {
        fn syscall_asm(&self, nr: i32, args: &[isize; 6]) -> isize {
            self.record(nr, args);
            match nr {
                NR_GETPID => isize::try_from(process::id()).unwrap_or(-1),
                NR_DUP => {
                    let oldfd = args[0];
                    if oldfd < 0 {
                        return -9; // -EBADF
                    }
                    let mut fds = self.open_fds.borrow_mut();
                    let new_fd = 3 + fds.len() as isize;
                    fds.push(new_fd);
                    new_fd
                }
                NR_CLOSE => {
                    let mut fds = self.open_fds.borrow_mut();
                    match fds.iter().position(|fd| *fd == args[0]) {
                        Some(index) => {
                            fds.remove(index);
                            0
                        }
                        None => -9, // -EBADF
                    }
                }
                NR_UNAME => self.uname_result,
                _ => -ENOSYS,
            }
        }

        fn sandbox_syscall_raw(&self, nr: i32, args: &[isize; 8]) -> (isize, isize) {
            let six = [args[0], args[1], args[2], args[3], args[4], args[5]];
            let ret = self.syscall_asm(nr, &six);
            (ret, 0)
        }
    }

    #[test]
    fn invalid_call_returns_enosys() {
        let kernel = FakeKernel::default();
        assert_eq!(Syscall::invalid_call(&kernel), -ENOSYS);
        // The call uses the invalid number, and all arguments are zero.
        assert_eq!(
            *kernel.calls.borrow(),
            vec![(INVALID_SYSCALL_NUMBER, vec![0, 0, 0, 0, 0, 0])]
        );
    }

    #[test]
    fn well_known_entry_point_passes_the_number_through() {
        // The machine code of the entry point is in the backend. Here the
        // number is checked: a negative number is passed as it is.
        let kernel = FakeKernel::default();
        let _ = Syscall::call(&kernel, -1, &[]);
        assert_eq!(kernel.calls.borrow()[0].0, -1);
    }

    #[test]
    fn trivial_syscall_no_args() {
        let kernel = FakeKernel::default();
        let pid = Syscall::call(&kernel, NR_GETPID, &[]);
        assert_eq!(pid, isize::try_from(process::id()).unwrap_or(-1));
    }

    #[test]
    fn trivial_syscall_one_arg() {
        let kernel = FakeKernel::default();
        let new_fd = Syscall::call(&kernel, NR_DUP, &[2]);
        assert!(new_fd >= 0);
        let close_return_value = Syscall::call(&kernel, NR_CLOSE, &[new_fd]);
        assert_eq!(close_return_value, 0);
    }

    #[test]
    fn trivial_failing_syscall_returns_negative_errno() {
        let kernel = FakeKernel::default();
        let ret = Syscall::call(&kernel, NR_DUP, &[-1]);
        assert_eq!(ret, -9);
    }

    #[test]
    fn synthetic_six_args_reach_the_trap() {
        // The C++ test installs a BPF trap for uname that copies the six
        // arguments. The fake kernel records the arguments of every call.
        let kernel = FakeKernel {
            uname_result: -12, // -ENOMEM
            ..FakeKernel::default()
        };
        let expected_value = 42isize;
        let syscall_args: [isize; 6] = std::array::from_fn(|i| expected_value + i as isize);
        assert_eq!(Syscall::call(&kernel, NR_UNAME, &syscall_args,), -12);
        let calls = kernel.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, syscall_args.to_vec());
    }

    #[test]
    fn missing_args_are_zero() {
        let kernel = FakeKernel::default();
        let _ = Syscall::call(&kernel, NR_UNAME, &[7, 8]);
        assert_eq!(kernel.calls.borrow()[0].1, vec![7, 8, 0, 0, 0, 0]);
    }

    #[test]
    #[should_panic(expected = "at most eight arguments")]
    fn more_than_eight_arguments_panic() {
        let kernel = FakeKernel::default();
        let _ = Syscall::call(&kernel, NR_UNAME, &[0; 9]);
    }

    /// A register array of the size of `gregs` for the target.
    fn regs() -> Vec<u64> {
        vec![0xffff; 64]
    }

    #[test]
    fn put_value_sets_the_result_register() {
        let mut regs = regs();
        assert!(put_value_in_ucontext_with(-2, &mut regs, &UCONTEXT, false));
        assert_eq!(regs[UCONTEXT.result], (-2i64) as u64);
        // The other registers are not touched.
        assert_eq!(regs[0], 0xffff);
    }

    #[test]
    fn put_value_on_mips_sets_the_error_flag_and_a_positive_errno() {
        // Use the slots of the target, which have the argument registers.
        let mut regs = regs();
        assert!(put_value_in_ucontext_with(-9, &mut regs, &UCONTEXT, true));
        assert_eq!(regs[UCONTEXT.result], 9);
        assert_eq!(regs[UCONTEXT.parm[3]], 1);

        let mut regs = regs_with(0xffff);
        assert!(put_value_in_ucontext_with(5, &mut regs, &UCONTEXT, true));
        assert_eq!(regs[UCONTEXT.result], 5);
        assert_eq!(regs[UCONTEXT.parm[3]], 0);
    }

    fn regs_with(value: u64) -> Vec<u64> {
        vec![value; 64]
    }

    #[test]
    fn put_value_reports_missing_slots() {
        let slots = RegisterSlots {
            result: 10,
            syscall: 0,
            ip: None,
            parm: &[],
        };
        let mut short = vec![0u64; 4];
        assert!(!put_value_in_ucontext_with(0, &mut short, &slots, false));
        assert_eq!(short, vec![0; 4]);
    }

    #[test]
    fn mips_result_negates_a_flagged_errno() {
        assert_eq!(mips_result(9, 1), -9);
        assert_eq!(mips_result(9, 0), 9);
        assert_eq!(mips_result(0, 0), 0);
    }
}
