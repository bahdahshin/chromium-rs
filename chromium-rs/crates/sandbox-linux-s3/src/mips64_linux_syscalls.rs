// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Linux system call numbers for MIPS N64, from
//! sandbox/linux/system_headers/mips64_linux_syscalls.h.

/// `__NR_Linux`: the first system call number of the MIPS N64 ABI. The header
/// takes it from `<asm/unistd.h>`, which is not in the source tree. The value is
/// the one that `sandbox/linux/bpf_dsl/syscall_set.cc` checks with a static_assert:
/// `MIN_SYSCALL == __NR_Linux` for the MIPS N64 ABI, with the comment "should be 5000".
pub const NR_LINUX: u32 = 5000;

/// Every system call number of the header, in the order of the header, with
/// its C++ name.
pub const ALL: &[(&str, u32)] = &[
    ("__NR_read", NR_READ),
    ("__NR_write", NR_WRITE),
    ("__NR_open", NR_OPEN),
    ("__NR_close", NR_CLOSE),
    ("__NR_stat", NR_STAT),
    ("__NR_fstat", NR_FSTAT),
    ("__NR_lstat", NR_LSTAT),
    ("__NR_poll", NR_POLL),
    ("__NR_lseek", NR_LSEEK),
    ("__NR_mmap", NR_MMAP),
    ("__NR_mprotect", NR_MPROTECT),
    ("__NR_munmap", NR_MUNMAP),
    ("__NR_brk", NR_BRK),
    ("__NR_rt_sigaction", NR_RT_SIGACTION),
    ("__NR_rt_sigprocmask", NR_RT_SIGPROCMASK),
    ("__NR_ioctl", NR_IOCTL),
    ("__NR_pread64", NR_PREAD64),
    ("__NR_pwrite64", NR_PWRITE64),
    ("__NR_readv", NR_READV),
    ("__NR_writev", NR_WRITEV),
    ("__NR_access", NR_ACCESS),
    ("__NR_pipe", NR_PIPE),
    ("__NR__newselect", NR__NEWSELECT),
    ("__NR_sched_yield", NR_SCHED_YIELD),
    ("__NR_mremap", NR_MREMAP),
    ("__NR_msync", NR_MSYNC),
    ("__NR_mincore", NR_MINCORE),
    ("__NR_madvise", NR_MADVISE),
    ("__NR_shmget", NR_SHMGET),
    ("__NR_shmat", NR_SHMAT),
    ("__NR_shmctl", NR_SHMCTL),
    ("__NR_dup", NR_DUP),
    ("__NR_dup2", NR_DUP2),
    ("__NR_pause", NR_PAUSE),
    ("__NR_nanosleep", NR_NANOSLEEP),
    ("__NR_getitimer", NR_GETITIMER),
    ("__NR_setitimer", NR_SETITIMER),
    ("__NR_alarm", NR_ALARM),
    ("__NR_getpid", NR_GETPID),
    ("__NR_sendfile", NR_SENDFILE),
    ("__NR_socket", NR_SOCKET),
    ("__NR_connect", NR_CONNECT),
    ("__NR_accept", NR_ACCEPT),
    ("__NR_sendto", NR_SENDTO),
    ("__NR_recvfrom", NR_RECVFROM),
    ("__NR_sendmsg", NR_SENDMSG),
    ("__NR_recvmsg", NR_RECVMSG),
    ("__NR_shutdown", NR_SHUTDOWN),
    ("__NR_bind", NR_BIND),
    ("__NR_listen", NR_LISTEN),
    ("__NR_getsockname", NR_GETSOCKNAME),
    ("__NR_getpeername", NR_GETPEERNAME),
    ("__NR_socketpair", NR_SOCKETPAIR),
    ("__NR_setsockopt", NR_SETSOCKOPT),
    ("__NR_getsockopt", NR_GETSOCKOPT),
    ("__NR_clone", NR_CLONE),
    ("__NR_fork", NR_FORK),
    ("__NR_execve", NR_EXECVE),
    ("__NR_exit", NR_EXIT),
    ("__NR_wait4", NR_WAIT4),
    ("__NR_kill", NR_KILL),
    ("__NR_uname", NR_UNAME),
    ("__NR_semget", NR_SEMGET),
    ("__NR_semop", NR_SEMOP),
    ("__NR_semctl", NR_SEMCTL),
    ("__NR_shmdt", NR_SHMDT),
    ("__NR_msgget", NR_MSGGET),
    ("__NR_msgsnd", NR_MSGSND),
    ("__NR_msgrcv", NR_MSGRCV),
    ("__NR_msgctl", NR_MSGCTL),
    ("__NR_fcntl", NR_FCNTL),
    ("__NR_flock", NR_FLOCK),
    ("__NR_fsync", NR_FSYNC),
    ("__NR_fdatasync", NR_FDATASYNC),
    ("__NR_truncate", NR_TRUNCATE),
    ("__NR_ftruncate", NR_FTRUNCATE),
    ("__NR_getdents", NR_GETDENTS),
    ("__NR_getcwd", NR_GETCWD),
    ("__NR_chdir", NR_CHDIR),
    ("__NR_fchdir", NR_FCHDIR),
    ("__NR_rename", NR_RENAME),
    ("__NR_mkdir", NR_MKDIR),
    ("__NR_rmdir", NR_RMDIR),
    ("__NR_creat", NR_CREAT),
    ("__NR_link", NR_LINK),
    ("__NR_unlink", NR_UNLINK),
    ("__NR_symlink", NR_SYMLINK),
    ("__NR_readlink", NR_READLINK),
    ("__NR_chmod", NR_CHMOD),
    ("__NR_fchmod", NR_FCHMOD),
    ("__NR_chown", NR_CHOWN),
    ("__NR_fchown", NR_FCHOWN),
    ("__NR_lchown", NR_LCHOWN),
    ("__NR_umask", NR_UMASK),
    ("__NR_gettimeofday", NR_GETTIMEOFDAY),
    ("__NR_getrlimit", NR_GETRLIMIT),
    ("__NR_getrusage", NR_GETRUSAGE),
    ("__NR_sysinfo", NR_SYSINFO),
    ("__NR_times", NR_TIMES),
    ("__NR_ptrace", NR_PTRACE),
    ("__NR_getuid", NR_GETUID),
    ("__NR_syslog", NR_SYSLOG),
    ("__NR_getgid", NR_GETGID),
    ("__NR_setuid", NR_SETUID),
    ("__NR_setgid", NR_SETGID),
    ("__NR_geteuid", NR_GETEUID),
    ("__NR_getegid", NR_GETEGID),
    ("__NR_setpgid", NR_SETPGID),
    ("__NR_getppid", NR_GETPPID),
    ("__NR_getpgrp", NR_GETPGRP),
    ("__NR_setsid", NR_SETSID),
    ("__NR_setreuid", NR_SETREUID),
    ("__NR_setregid", NR_SETREGID),
    ("__NR_getgroups", NR_GETGROUPS),
    ("__NR_setgroups", NR_SETGROUPS),
    ("__NR_setresuid", NR_SETRESUID),
    ("__NR_getresuid", NR_GETRESUID),
    ("__NR_setresgid", NR_SETRESGID),
    ("__NR_getresgid", NR_GETRESGID),
    ("__NR_getpgid", NR_GETPGID),
    ("__NR_setfsuid", NR_SETFSUID),
    ("__NR_setfsgid", NR_SETFSGID),
    ("__NR_getsid", NR_GETSID),
    ("__NR_capget", NR_CAPGET),
    ("__NR_capset", NR_CAPSET),
    ("__NR_rt_sigpending", NR_RT_SIGPENDING),
    ("__NR_rt_sigtimedwait", NR_RT_SIGTIMEDWAIT),
    ("__NR_rt_sigqueueinfo", NR_RT_SIGQUEUEINFO),
    ("__NR_rt_sigsuspend", NR_RT_SIGSUSPEND),
    ("__NR_sigaltstack", NR_SIGALTSTACK),
    ("__NR_utime", NR_UTIME),
    ("__NR_mknod", NR_MKNOD),
    ("__NR_personality", NR_PERSONALITY),
    ("__NR_ustat", NR_USTAT),
    ("__NR_statfs", NR_STATFS),
    ("__NR_fstatfs", NR_FSTATFS),
    ("__NR_sysfs", NR_SYSFS),
    ("__NR_getpriority", NR_GETPRIORITY),
    ("__NR_setpriority", NR_SETPRIORITY),
    ("__NR_sched_setparam", NR_SCHED_SETPARAM),
    ("__NR_sched_getparam", NR_SCHED_GETPARAM),
    ("__NR_sched_setscheduler", NR_SCHED_SETSCHEDULER),
    ("__NR_sched_getscheduler", NR_SCHED_GETSCHEDULER),
    ("__NR_sched_get_priority_max", NR_SCHED_GET_PRIORITY_MAX),
    ("__NR_sched_get_priority_min", NR_SCHED_GET_PRIORITY_MIN),
    ("__NR_sched_rr_get_interval", NR_SCHED_RR_GET_INTERVAL),
    ("__NR_mlock", NR_MLOCK),
    ("__NR_munlock", NR_MUNLOCK),
    ("__NR_mlockall", NR_MLOCKALL),
    ("__NR_munlockall", NR_MUNLOCKALL),
    ("__NR_vhangup", NR_VHANGUP),
    ("__NR_pivot_root", NR_PIVOT_ROOT),
    ("__NR__sysctl", NR__SYSCTL),
    ("__NR_prctl", NR_PRCTL),
    ("__NR_adjtimex", NR_ADJTIMEX),
    ("__NR_setrlimit", NR_SETRLIMIT),
    ("__NR_chroot", NR_CHROOT),
    ("__NR_sync", NR_SYNC),
    ("__NR_acct", NR_ACCT),
    ("__NR_settimeofday", NR_SETTIMEOFDAY),
    ("__NR_mount", NR_MOUNT),
    ("__NR_umount2", NR_UMOUNT2),
    ("__NR_swapon", NR_SWAPON),
    ("__NR_swapoff", NR_SWAPOFF),
    ("__NR_reboot", NR_REBOOT),
    ("__NR_sethostname", NR_SETHOSTNAME),
    ("__NR_setdomainname", NR_SETDOMAINNAME),
    ("__NR_create_module", NR_CREATE_MODULE),
    ("__NR_init_module", NR_INIT_MODULE),
    ("__NR_delete_module", NR_DELETE_MODULE),
    ("__NR_get_kernel_syms", NR_GET_KERNEL_SYMS),
    ("__NR_query_module", NR_QUERY_MODULE),
    ("__NR_quotactl", NR_QUOTACTL),
    ("__NR_nfsservctl", NR_NFSSERVCTL),
    ("__NR_getpmsg", NR_GETPMSG),
    ("__NR_putpmsg", NR_PUTPMSG),
    ("__NR_afs_syscall", NR_AFS_SYSCALL),
    ("__NR_reserved177", NR_RESERVED177),
    ("__NR_gettid", NR_GETTID),
    ("__NR_readahead", NR_READAHEAD),
    ("__NR_setxattr", NR_SETXATTR),
    ("__NR_lsetxattr", NR_LSETXATTR),
    ("__NR_fsetxattr", NR_FSETXATTR),
    ("__NR_getxattr", NR_GETXATTR),
    ("__NR_lgetxattr", NR_LGETXATTR),
    ("__NR_fgetxattr", NR_FGETXATTR),
    ("__NR_listxattr", NR_LISTXATTR),
    ("__NR_llistxattr", NR_LLISTXATTR),
    ("__NR_flistxattr", NR_FLISTXATTR),
    ("__NR_removexattr", NR_REMOVEXATTR),
    ("__NR_lremovexattr", NR_LREMOVEXATTR),
    ("__NR_fremovexattr", NR_FREMOVEXATTR),
    ("__NR_tkill", NR_TKILL),
    ("__NR_reserved193", NR_RESERVED193),
    ("__NR_futex", NR_FUTEX),
    ("__NR_sched_setaffinity", NR_SCHED_SETAFFINITY),
    ("__NR_sched_getaffinity", NR_SCHED_GETAFFINITY),
    ("__NR_cacheflush", NR_CACHEFLUSH),
    ("__NR_cachectl", NR_CACHECTL),
    ("__NR_sysmips", NR_SYSMIPS),
    ("__NR_io_setup", NR_IO_SETUP),
    ("__NR_io_destroy", NR_IO_DESTROY),
    ("__NR_io_getevents", NR_IO_GETEVENTS),
    ("__NR_io_submit", NR_IO_SUBMIT),
    ("__NR_io_cancel", NR_IO_CANCEL),
    ("__NR_exit_group", NR_EXIT_GROUP),
    ("__NR_lookup_dcookie", NR_LOOKUP_DCOOKIE),
    ("__NR_epoll_create", NR_EPOLL_CREATE),
    ("__NR_epoll_ctl", NR_EPOLL_CTL),
    ("__NR_epoll_wait", NR_EPOLL_WAIT),
    ("__NR_remap_file_pages", NR_REMAP_FILE_PAGES),
    ("__NR_rt_sigreturn", NR_RT_SIGRETURN),
    ("__NR_set_tid_address", NR_SET_TID_ADDRESS),
    ("__NR_restart_syscall", NR_RESTART_SYSCALL),
    ("__NR_semtimedop", NR_SEMTIMEDOP),
    ("__NR_fadvise64", NR_FADVISE64),
    ("__NR_timer_create", NR_TIMER_CREATE),
    ("__NR_timer_settime", NR_TIMER_SETTIME),
    ("__NR_timer_gettime", NR_TIMER_GETTIME),
    ("__NR_timer_getoverrun", NR_TIMER_GETOVERRUN),
    ("__NR_timer_delete", NR_TIMER_DELETE),
    ("__NR_clock_settime", NR_CLOCK_SETTIME),
    ("__NR_clock_gettime", NR_CLOCK_GETTIME),
    ("__NR_clock_getres", NR_CLOCK_GETRES),
    ("__NR_clock_nanosleep", NR_CLOCK_NANOSLEEP),
    ("__NR_tgkill", NR_TGKILL),
    ("__NR_utimes", NR_UTIMES),
    ("__NR_mbind", NR_MBIND),
    ("__NR_get_mempolicy", NR_GET_MEMPOLICY),
    ("__NR_set_mempolicy", NR_SET_MEMPOLICY),
    ("__NR_mq_open", NR_MQ_OPEN),
    ("__NR_mq_unlink", NR_MQ_UNLINK),
    ("__NR_mq_timedsend", NR_MQ_TIMEDSEND),
    ("__NR_mq_timedreceive", NR_MQ_TIMEDRECEIVE),
    ("__NR_mq_notify", NR_MQ_NOTIFY),
    ("__NR_mq_getsetattr", NR_MQ_GETSETATTR),
    ("__NR_vserver", NR_VSERVER),
    ("__NR_waitid", NR_WAITID),
    ("__NR_add_key", NR_ADD_KEY),
    ("__NR_request_key", NR_REQUEST_KEY),
    ("__NR_keyctl", NR_KEYCTL),
    ("__NR_set_thread_area", NR_SET_THREAD_AREA),
    ("__NR_inotify_init", NR_INOTIFY_INIT),
    ("__NR_inotify_add_watch", NR_INOTIFY_ADD_WATCH),
    ("__NR_inotify_rm_watch", NR_INOTIFY_RM_WATCH),
    ("__NR_migrate_pages", NR_MIGRATE_PAGES),
    ("__NR_openat", NR_OPENAT),
    ("__NR_mkdirat", NR_MKDIRAT),
    ("__NR_mknodat", NR_MKNODAT),
    ("__NR_fchownat", NR_FCHOWNAT),
    ("__NR_futimesat", NR_FUTIMESAT),
    ("__NR_newfstatat", NR_NEWFSTATAT),
    ("__NR_unlinkat", NR_UNLINKAT),
    ("__NR_renameat", NR_RENAMEAT),
    ("__NR_linkat", NR_LINKAT),
    ("__NR_symlinkat", NR_SYMLINKAT),
    ("__NR_readlinkat", NR_READLINKAT),
    ("__NR_fchmodat", NR_FCHMODAT),
    ("__NR_faccessat", NR_FACCESSAT),
    ("__NR_pselect6", NR_PSELECT6),
    ("__NR_ppoll", NR_PPOLL),
    ("__NR_unshare", NR_UNSHARE),
    ("__NR_splice", NR_SPLICE),
    ("__NR_sync_file_range", NR_SYNC_FILE_RANGE),
    ("__NR_tee", NR_TEE),
    ("__NR_vmsplice", NR_VMSPLICE),
    ("__NR_move_pages", NR_MOVE_PAGES),
    ("__NR_set_robust_list", NR_SET_ROBUST_LIST),
    ("__NR_get_robust_list", NR_GET_ROBUST_LIST),
    ("__NR_kexec_load", NR_KEXEC_LOAD),
    ("__NR_getcpu", NR_GETCPU),
    ("__NR_epoll_pwait", NR_EPOLL_PWAIT),
    ("__NR_ioprio_set", NR_IOPRIO_SET),
    ("__NR_ioprio_get", NR_IOPRIO_GET),
    ("__NR_utimensat", NR_UTIMENSAT),
    ("__NR_signalfd", NR_SIGNALFD),
    ("__NR_timerfd", NR_TIMERFD),
    ("__NR_eventfd", NR_EVENTFD),
    ("__NR_fallocate", NR_FALLOCATE),
    ("__NR_timerfd_create", NR_TIMERFD_CREATE),
    ("__NR_timerfd_gettime", NR_TIMERFD_GETTIME),
    ("__NR_timerfd_settime", NR_TIMERFD_SETTIME),
    ("__NR_signalfd4", NR_SIGNALFD4),
    ("__NR_eventfd2", NR_EVENTFD2),
    ("__NR_epoll_create1", NR_EPOLL_CREATE1),
    ("__NR_dup3", NR_DUP3),
    ("__NR_pipe2", NR_PIPE2),
    ("__NR_inotify_init1", NR_INOTIFY_INIT1),
    ("__NR_preadv", NR_PREADV),
    ("__NR_pwritev", NR_PWRITEV),
    ("__NR_rt_tgsigqueueinfo", NR_RT_TGSIGQUEUEINFO),
    ("__NR_perf_event_open", NR_PERF_EVENT_OPEN),
    ("__NR_accept4", NR_ACCEPT4),
    ("__NR_recvmmsg", NR_RECVMMSG),
    ("__NR_fanotify_init", NR_FANOTIFY_INIT),
    ("__NR_fanotify_mark", NR_FANOTIFY_MARK),
    ("__NR_prlimit64", NR_PRLIMIT64),
    ("__NR_name_to_handle_at", NR_NAME_TO_HANDLE_AT),
    ("__NR_open_by_handle_at", NR_OPEN_BY_HANDLE_AT),
    ("__NR_clock_adjtime", NR_CLOCK_ADJTIME),
    ("__NR_syncfs", NR_SYNCFS),
    ("__NR_sendmmsg", NR_SENDMMSG),
    ("__NR_setns", NR_SETNS),
    ("__NR_process_vm_readv", NR_PROCESS_VM_READV),
    ("__NR_process_vm_writev", NR_PROCESS_VM_WRITEV),
    ("__NR_kcmp", NR_KCMP),
    ("__NR_finit_module", NR_FINIT_MODULE),
    ("__NR_getdents64", NR_GETDENTS64),
    ("__NR_sched_setattr", NR_SCHED_SETATTR),
    ("__NR_sched_getattr", NR_SCHED_GETATTR),
    ("__NR_renameat2", NR_RENAMEAT2),
    ("__NR_seccomp", NR_SECCOMP),
    ("__NR_getrandom", NR_GETRANDOM),
    ("__NR_memfd_create", NR_MEMFD_CREATE),
    ("__NR_bpf", NR_BPF),
    ("__NR_execveat", NR_EXECVEAT),
    ("__NR_userfaultfd", NR_USERFAULTFD),
    ("__NR_membarrier", NR_MEMBARRIER),
    ("__NR_mlock2", NR_MLOCK2),
    ("__NR_copy_file_range", NR_COPY_FILE_RANGE),
    ("__NR_preadv2", NR_PREADV2),
    ("__NR_pwritev2", NR_PWRITEV2),
    ("__NR_pkey_mprotect", NR_PKEY_MPROTECT),
    ("__NR_pkey_alloc", NR_PKEY_ALLOC),
    ("__NR_pkey_free", NR_PKEY_FREE),
    ("__NR_statx", NR_STATX),
    ("__NR_rseq", NR_RSEQ),
    ("__NR_io_pgetevents", NR_IO_PGETEVENTS),
    ("__NR_pidfd_send_signal", NR_PIDFD_SEND_SIGNAL),
    ("__NR_io_uring_setup", NR_IO_URING_SETUP),
    ("__NR_io_uring_enter", NR_IO_URING_ENTER),
    ("__NR_io_uring_register", NR_IO_URING_REGISTER),
    ("__NR_open_tree", NR_OPEN_TREE),
    ("__NR_move_mount", NR_MOVE_MOUNT),
    ("__NR_fsopen", NR_FSOPEN),
    ("__NR_fsconfig", NR_FSCONFIG),
    ("__NR_fsmount", NR_FSMOUNT),
    ("__NR_fspick", NR_FSPICK),
    ("__NR_pidfd_open", NR_PIDFD_OPEN),
    ("__NR_clone3", NR_CLONE3),
    ("__NR_close_range", NR_CLOSE_RANGE),
    ("__NR_openat2", NR_OPENAT2),
    ("__NR_pidfd_getfd", NR_PIDFD_GETFD),
    ("__NR_faccessat2", NR_FACCESSAT2),
    ("__NR_process_madvise", NR_PROCESS_MADVISE),
    ("__NR_epoll_pwait2", NR_EPOLL_PWAIT2),
    ("__NR_mount_setattr", NR_MOUNT_SETATTR),
    ("__NR_landlock_create_ruleset", NR_LANDLOCK_CREATE_RULESET),
    ("__NR_landlock_add_rule", NR_LANDLOCK_ADD_RULE),
    ("__NR_landlock_restrict_self", NR_LANDLOCK_RESTRICT_SELF),
    ("__NR_process_mrelease", NR_PROCESS_MRELEASE),
    ("__NR_futex_waitv", NR_FUTEX_WAITV),
    ("__NR_set_mempolicy_home_node", NR_SET_MEMPOLICY_HOME_NODE),
    ("__NR_cachestat", NR_CACHESTAT),
    ("__NR_fchmodat2", NR_FCHMODAT2),
    ("__NR_map_shadow_stack", NR_MAP_SHADOW_STACK),
    ("__NR_futex_wake", NR_FUTEX_WAKE),
    ("__NR_futex_wait", NR_FUTEX_WAIT),
    ("__NR_futex_requeue", NR_FUTEX_REQUEUE),
    ("__NR_statmount", NR_STATMOUNT),
    ("__NR_listmount", NR_LISTMOUNT),
    ("__NR_lsm_get_self_attr", NR_LSM_GET_SELF_ATTR),
    ("__NR_lsm_set_self_attr", NR_LSM_SET_SELF_ATTR),
    ("__NR_lsm_list_modules", NR_LSM_LIST_MODULES),
    ("__NR_mseal", NR_MSEAL),
];

/// `__NR_read`: `__NR_Linux + 0`.
pub const NR_READ: u32 = NR_LINUX;
/// `__NR_write`: `__NR_Linux + 1`.
pub const NR_WRITE: u32 = NR_LINUX + 1;
/// `__NR_open`: `__NR_Linux + 2`.
pub const NR_OPEN: u32 = NR_LINUX + 2;
/// `__NR_close`: `__NR_Linux + 3`.
pub const NR_CLOSE: u32 = NR_LINUX + 3;
/// `__NR_stat`: `__NR_Linux + 4`.
pub const NR_STAT: u32 = NR_LINUX + 4;
/// `__NR_fstat`: `__NR_Linux + 5`.
pub const NR_FSTAT: u32 = NR_LINUX + 5;
/// `__NR_lstat`: `__NR_Linux + 6`.
pub const NR_LSTAT: u32 = NR_LINUX + 6;
/// `__NR_poll`: `__NR_Linux + 7`.
pub const NR_POLL: u32 = NR_LINUX + 7;
/// `__NR_lseek`: `__NR_Linux + 8`.
pub const NR_LSEEK: u32 = NR_LINUX + 8;
/// `__NR_mmap`: `__NR_Linux + 9`.
pub const NR_MMAP: u32 = NR_LINUX + 9;
/// `__NR_mprotect`: `__NR_Linux + 10`.
pub const NR_MPROTECT: u32 = NR_LINUX + 10;
/// `__NR_munmap`: `__NR_Linux + 11`.
pub const NR_MUNMAP: u32 = NR_LINUX + 11;
/// `__NR_brk`: `__NR_Linux + 12`.
pub const NR_BRK: u32 = NR_LINUX + 12;
/// `__NR_rt_sigaction`: `__NR_Linux + 13`.
pub const NR_RT_SIGACTION: u32 = NR_LINUX + 13;
/// `__NR_rt_sigprocmask`: `__NR_Linux + 14`.
pub const NR_RT_SIGPROCMASK: u32 = NR_LINUX + 14;
/// `__NR_ioctl`: `__NR_Linux + 15`.
pub const NR_IOCTL: u32 = NR_LINUX + 15;
/// `__NR_pread64`: `__NR_Linux + 16`.
pub const NR_PREAD64: u32 = NR_LINUX + 16;
/// `__NR_pwrite64`: `__NR_Linux + 17`.
pub const NR_PWRITE64: u32 = NR_LINUX + 17;
/// `__NR_readv`: `__NR_Linux + 18`.
pub const NR_READV: u32 = NR_LINUX + 18;
/// `__NR_writev`: `__NR_Linux + 19`.
pub const NR_WRITEV: u32 = NR_LINUX + 19;
/// `__NR_access`: `__NR_Linux + 20`.
pub const NR_ACCESS: u32 = NR_LINUX + 20;
/// `__NR_pipe`: `__NR_Linux + 21`.
pub const NR_PIPE: u32 = NR_LINUX + 21;
/// `__NR__newselect`: `__NR_Linux + 22`.
pub const NR__NEWSELECT: u32 = NR_LINUX + 22;
/// `__NR_sched_yield`: `__NR_Linux + 23`.
pub const NR_SCHED_YIELD: u32 = NR_LINUX + 23;
/// `__NR_mremap`: `__NR_Linux + 24`.
pub const NR_MREMAP: u32 = NR_LINUX + 24;
/// `__NR_msync`: `__NR_Linux + 25`.
pub const NR_MSYNC: u32 = NR_LINUX + 25;
/// `__NR_mincore`: `__NR_Linux + 26`.
pub const NR_MINCORE: u32 = NR_LINUX + 26;
/// `__NR_madvise`: `__NR_Linux + 27`.
pub const NR_MADVISE: u32 = NR_LINUX + 27;
/// `__NR_shmget`: `__NR_Linux + 28`.
pub const NR_SHMGET: u32 = NR_LINUX + 28;
/// `__NR_shmat`: `__NR_Linux + 29`.
pub const NR_SHMAT: u32 = NR_LINUX + 29;
/// `__NR_shmctl`: `__NR_Linux + 30`.
pub const NR_SHMCTL: u32 = NR_LINUX + 30;
/// `__NR_dup`: `__NR_Linux + 31`.
pub const NR_DUP: u32 = NR_LINUX + 31;
/// `__NR_dup2`: `__NR_Linux + 32`.
pub const NR_DUP2: u32 = NR_LINUX + 32;
/// `__NR_pause`: `__NR_Linux + 33`.
pub const NR_PAUSE: u32 = NR_LINUX + 33;
/// `__NR_nanosleep`: `__NR_Linux + 34`.
pub const NR_NANOSLEEP: u32 = NR_LINUX + 34;
/// `__NR_getitimer`: `__NR_Linux + 35`.
pub const NR_GETITIMER: u32 = NR_LINUX + 35;
/// `__NR_setitimer`: `__NR_Linux + 36`.
pub const NR_SETITIMER: u32 = NR_LINUX + 36;
/// `__NR_alarm`: `__NR_Linux + 37`.
pub const NR_ALARM: u32 = NR_LINUX + 37;
/// `__NR_getpid`: `__NR_Linux + 38`.
pub const NR_GETPID: u32 = NR_LINUX + 38;
/// `__NR_sendfile`: `__NR_Linux + 39`.
pub const NR_SENDFILE: u32 = NR_LINUX + 39;
/// `__NR_socket`: `__NR_Linux + 40`.
pub const NR_SOCKET: u32 = NR_LINUX + 40;
/// `__NR_connect`: `__NR_Linux + 41`.
pub const NR_CONNECT: u32 = NR_LINUX + 41;
/// `__NR_accept`: `__NR_Linux + 42`.
pub const NR_ACCEPT: u32 = NR_LINUX + 42;
/// `__NR_sendto`: `__NR_Linux + 43`.
pub const NR_SENDTO: u32 = NR_LINUX + 43;
/// `__NR_recvfrom`: `__NR_Linux + 44`.
pub const NR_RECVFROM: u32 = NR_LINUX + 44;
/// `__NR_sendmsg`: `__NR_Linux + 45`.
pub const NR_SENDMSG: u32 = NR_LINUX + 45;
/// `__NR_recvmsg`: `__NR_Linux + 46`.
pub const NR_RECVMSG: u32 = NR_LINUX + 46;
/// `__NR_shutdown`: `__NR_Linux + 47`.
pub const NR_SHUTDOWN: u32 = NR_LINUX + 47;
/// `__NR_bind`: `__NR_Linux + 48`.
pub const NR_BIND: u32 = NR_LINUX + 48;
/// `__NR_listen`: `__NR_Linux + 49`.
pub const NR_LISTEN: u32 = NR_LINUX + 49;
/// `__NR_getsockname`: `__NR_Linux + 50`.
pub const NR_GETSOCKNAME: u32 = NR_LINUX + 50;
/// `__NR_getpeername`: `__NR_Linux + 51`.
pub const NR_GETPEERNAME: u32 = NR_LINUX + 51;
/// `__NR_socketpair`: `__NR_Linux + 52`.
pub const NR_SOCKETPAIR: u32 = NR_LINUX + 52;
/// `__NR_setsockopt`: `__NR_Linux + 53`.
pub const NR_SETSOCKOPT: u32 = NR_LINUX + 53;
/// `__NR_getsockopt`: `__NR_Linux + 54`.
pub const NR_GETSOCKOPT: u32 = NR_LINUX + 54;
/// `__NR_clone`: `__NR_Linux + 55`.
pub const NR_CLONE: u32 = NR_LINUX + 55;
/// `__NR_fork`: `__NR_Linux + 56`.
pub const NR_FORK: u32 = NR_LINUX + 56;
/// `__NR_execve`: `__NR_Linux + 57`.
pub const NR_EXECVE: u32 = NR_LINUX + 57;
/// `__NR_exit`: `__NR_Linux + 58`.
pub const NR_EXIT: u32 = NR_LINUX + 58;
/// `__NR_wait4`: `__NR_Linux + 59`.
pub const NR_WAIT4: u32 = NR_LINUX + 59;
/// `__NR_kill`: `__NR_Linux + 60`.
pub const NR_KILL: u32 = NR_LINUX + 60;
/// `__NR_uname`: `__NR_Linux + 61`.
pub const NR_UNAME: u32 = NR_LINUX + 61;
/// `__NR_semget`: `__NR_Linux + 62`.
pub const NR_SEMGET: u32 = NR_LINUX + 62;
/// `__NR_semop`: `__NR_Linux + 63`.
pub const NR_SEMOP: u32 = NR_LINUX + 63;
/// `__NR_semctl`: `__NR_Linux + 64`.
pub const NR_SEMCTL: u32 = NR_LINUX + 64;
/// `__NR_shmdt`: `__NR_Linux + 65`.
pub const NR_SHMDT: u32 = NR_LINUX + 65;
/// `__NR_msgget`: `__NR_Linux + 66`.
pub const NR_MSGGET: u32 = NR_LINUX + 66;
/// `__NR_msgsnd`: `__NR_Linux + 67`.
pub const NR_MSGSND: u32 = NR_LINUX + 67;
/// `__NR_msgrcv`: `__NR_Linux + 68`.
pub const NR_MSGRCV: u32 = NR_LINUX + 68;
/// `__NR_msgctl`: `__NR_Linux + 69`.
pub const NR_MSGCTL: u32 = NR_LINUX + 69;
/// `__NR_fcntl`: `__NR_Linux + 70`.
pub const NR_FCNTL: u32 = NR_LINUX + 70;
/// `__NR_flock`: `__NR_Linux + 71`.
pub const NR_FLOCK: u32 = NR_LINUX + 71;
/// `__NR_fsync`: `__NR_Linux + 72`.
pub const NR_FSYNC: u32 = NR_LINUX + 72;
/// `__NR_fdatasync`: `__NR_Linux + 73`.
pub const NR_FDATASYNC: u32 = NR_LINUX + 73;
/// `__NR_truncate`: `__NR_Linux + 74`.
pub const NR_TRUNCATE: u32 = NR_LINUX + 74;
/// `__NR_ftruncate`: `__NR_Linux + 75`.
pub const NR_FTRUNCATE: u32 = NR_LINUX + 75;
/// `__NR_getdents`: `__NR_Linux + 76`.
pub const NR_GETDENTS: u32 = NR_LINUX + 76;
/// `__NR_getcwd`: `__NR_Linux + 77`.
pub const NR_GETCWD: u32 = NR_LINUX + 77;
/// `__NR_chdir`: `__NR_Linux + 78`.
pub const NR_CHDIR: u32 = NR_LINUX + 78;
/// `__NR_fchdir`: `__NR_Linux + 79`.
pub const NR_FCHDIR: u32 = NR_LINUX + 79;
/// `__NR_rename`: `__NR_Linux + 80`.
pub const NR_RENAME: u32 = NR_LINUX + 80;
/// `__NR_mkdir`: `__NR_Linux + 81`.
pub const NR_MKDIR: u32 = NR_LINUX + 81;
/// `__NR_rmdir`: `__NR_Linux + 82`.
pub const NR_RMDIR: u32 = NR_LINUX + 82;
/// `__NR_creat`: `__NR_Linux + 83`.
pub const NR_CREAT: u32 = NR_LINUX + 83;
/// `__NR_link`: `__NR_Linux + 84`.
pub const NR_LINK: u32 = NR_LINUX + 84;
/// `__NR_unlink`: `__NR_Linux + 85`.
pub const NR_UNLINK: u32 = NR_LINUX + 85;
/// `__NR_symlink`: `__NR_Linux + 86`.
pub const NR_SYMLINK: u32 = NR_LINUX + 86;
/// `__NR_readlink`: `__NR_Linux + 87`.
pub const NR_READLINK: u32 = NR_LINUX + 87;
/// `__NR_chmod`: `__NR_Linux + 88`.
pub const NR_CHMOD: u32 = NR_LINUX + 88;
/// `__NR_fchmod`: `__NR_Linux + 89`.
pub const NR_FCHMOD: u32 = NR_LINUX + 89;
/// `__NR_chown`: `__NR_Linux + 90`.
pub const NR_CHOWN: u32 = NR_LINUX + 90;
/// `__NR_fchown`: `__NR_Linux + 91`.
pub const NR_FCHOWN: u32 = NR_LINUX + 91;
/// `__NR_lchown`: `__NR_Linux + 92`.
pub const NR_LCHOWN: u32 = NR_LINUX + 92;
/// `__NR_umask`: `__NR_Linux + 93`.
pub const NR_UMASK: u32 = NR_LINUX + 93;
/// `__NR_gettimeofday`: `__NR_Linux + 94`.
pub const NR_GETTIMEOFDAY: u32 = NR_LINUX + 94;
/// `__NR_getrlimit`: `__NR_Linux + 95`.
pub const NR_GETRLIMIT: u32 = NR_LINUX + 95;
/// `__NR_getrusage`: `__NR_Linux + 96`.
pub const NR_GETRUSAGE: u32 = NR_LINUX + 96;
/// `__NR_sysinfo`: `__NR_Linux + 97`.
pub const NR_SYSINFO: u32 = NR_LINUX + 97;
/// `__NR_times`: `__NR_Linux + 98`.
pub const NR_TIMES: u32 = NR_LINUX + 98;
/// `__NR_ptrace`: `__NR_Linux + 99`.
pub const NR_PTRACE: u32 = NR_LINUX + 99;
/// `__NR_getuid`: `__NR_Linux + 100`.
pub const NR_GETUID: u32 = NR_LINUX + 100;
/// `__NR_syslog`: `__NR_Linux + 101`.
pub const NR_SYSLOG: u32 = NR_LINUX + 101;
/// `__NR_getgid`: `__NR_Linux + 102`.
pub const NR_GETGID: u32 = NR_LINUX + 102;
/// `__NR_setuid`: `__NR_Linux + 103`.
pub const NR_SETUID: u32 = NR_LINUX + 103;
/// `__NR_setgid`: `__NR_Linux + 104`.
pub const NR_SETGID: u32 = NR_LINUX + 104;
/// `__NR_geteuid`: `__NR_Linux + 105`.
pub const NR_GETEUID: u32 = NR_LINUX + 105;
/// `__NR_getegid`: `__NR_Linux + 106`.
pub const NR_GETEGID: u32 = NR_LINUX + 106;
/// `__NR_setpgid`: `__NR_Linux + 107`.
pub const NR_SETPGID: u32 = NR_LINUX + 107;
/// `__NR_getppid`: `__NR_Linux + 108`.
pub const NR_GETPPID: u32 = NR_LINUX + 108;
/// `__NR_getpgrp`: `__NR_Linux + 109`.
pub const NR_GETPGRP: u32 = NR_LINUX + 109;
/// `__NR_setsid`: `__NR_Linux + 110`.
pub const NR_SETSID: u32 = NR_LINUX + 110;
/// `__NR_setreuid`: `__NR_Linux + 111`.
pub const NR_SETREUID: u32 = NR_LINUX + 111;
/// `__NR_setregid`: `__NR_Linux + 112`.
pub const NR_SETREGID: u32 = NR_LINUX + 112;
/// `__NR_getgroups`: `__NR_Linux + 113`.
pub const NR_GETGROUPS: u32 = NR_LINUX + 113;
/// `__NR_setgroups`: `__NR_Linux + 114`.
pub const NR_SETGROUPS: u32 = NR_LINUX + 114;
/// `__NR_setresuid`: `__NR_Linux + 115`.
pub const NR_SETRESUID: u32 = NR_LINUX + 115;
/// `__NR_getresuid`: `__NR_Linux + 116`.
pub const NR_GETRESUID: u32 = NR_LINUX + 116;
/// `__NR_setresgid`: `__NR_Linux + 117`.
pub const NR_SETRESGID: u32 = NR_LINUX + 117;
/// `__NR_getresgid`: `__NR_Linux + 118`.
pub const NR_GETRESGID: u32 = NR_LINUX + 118;
/// `__NR_getpgid`: `__NR_Linux + 119`.
pub const NR_GETPGID: u32 = NR_LINUX + 119;
/// `__NR_setfsuid`: `__NR_Linux + 120`.
pub const NR_SETFSUID: u32 = NR_LINUX + 120;
/// `__NR_setfsgid`: `__NR_Linux + 121`.
pub const NR_SETFSGID: u32 = NR_LINUX + 121;
/// `__NR_getsid`: `__NR_Linux + 122`.
pub const NR_GETSID: u32 = NR_LINUX + 122;
/// `__NR_capget`: `__NR_Linux + 123`.
pub const NR_CAPGET: u32 = NR_LINUX + 123;
/// `__NR_capset`: `__NR_Linux + 124`.
pub const NR_CAPSET: u32 = NR_LINUX + 124;
/// `__NR_rt_sigpending`: `__NR_Linux + 125`.
pub const NR_RT_SIGPENDING: u32 = NR_LINUX + 125;
/// `__NR_rt_sigtimedwait`: `__NR_Linux + 126`.
pub const NR_RT_SIGTIMEDWAIT: u32 = NR_LINUX + 126;
/// `__NR_rt_sigqueueinfo`: `__NR_Linux + 127`.
pub const NR_RT_SIGQUEUEINFO: u32 = NR_LINUX + 127;
/// `__NR_rt_sigsuspend`: `__NR_Linux + 128`.
pub const NR_RT_SIGSUSPEND: u32 = NR_LINUX + 128;
/// `__NR_sigaltstack`: `__NR_Linux + 129`.
pub const NR_SIGALTSTACK: u32 = NR_LINUX + 129;
/// `__NR_utime`: `__NR_Linux + 130`.
pub const NR_UTIME: u32 = NR_LINUX + 130;
/// `__NR_mknod`: `__NR_Linux + 131`.
pub const NR_MKNOD: u32 = NR_LINUX + 131;
/// `__NR_personality`: `__NR_Linux + 132`.
pub const NR_PERSONALITY: u32 = NR_LINUX + 132;
/// `__NR_ustat`: `__NR_Linux + 133`.
pub const NR_USTAT: u32 = NR_LINUX + 133;
/// `__NR_statfs`: `__NR_Linux + 134`.
pub const NR_STATFS: u32 = NR_LINUX + 134;
/// `__NR_fstatfs`: `__NR_Linux + 135`.
pub const NR_FSTATFS: u32 = NR_LINUX + 135;
/// `__NR_sysfs`: `__NR_Linux + 136`.
pub const NR_SYSFS: u32 = NR_LINUX + 136;
/// `__NR_getpriority`: `__NR_Linux + 137`.
pub const NR_GETPRIORITY: u32 = NR_LINUX + 137;
/// `__NR_setpriority`: `__NR_Linux + 138`.
pub const NR_SETPRIORITY: u32 = NR_LINUX + 138;
/// `__NR_sched_setparam`: `__NR_Linux + 139`.
pub const NR_SCHED_SETPARAM: u32 = NR_LINUX + 139;
/// `__NR_sched_getparam`: `__NR_Linux + 140`.
pub const NR_SCHED_GETPARAM: u32 = NR_LINUX + 140;
/// `__NR_sched_setscheduler`: `__NR_Linux + 141`.
pub const NR_SCHED_SETSCHEDULER: u32 = NR_LINUX + 141;
/// `__NR_sched_getscheduler`: `__NR_Linux + 142`.
pub const NR_SCHED_GETSCHEDULER: u32 = NR_LINUX + 142;
/// `__NR_sched_get_priority_max`: `__NR_Linux + 143`.
pub const NR_SCHED_GET_PRIORITY_MAX: u32 = NR_LINUX + 143;
/// `__NR_sched_get_priority_min`: `__NR_Linux + 144`.
pub const NR_SCHED_GET_PRIORITY_MIN: u32 = NR_LINUX + 144;
/// `__NR_sched_rr_get_interval`: `__NR_Linux + 145`.
pub const NR_SCHED_RR_GET_INTERVAL: u32 = NR_LINUX + 145;
/// `__NR_mlock`: `__NR_Linux + 146`.
pub const NR_MLOCK: u32 = NR_LINUX + 146;
/// `__NR_munlock`: `__NR_Linux + 147`.
pub const NR_MUNLOCK: u32 = NR_LINUX + 147;
/// `__NR_mlockall`: `__NR_Linux + 148`.
pub const NR_MLOCKALL: u32 = NR_LINUX + 148;
/// `__NR_munlockall`: `__NR_Linux + 149`.
pub const NR_MUNLOCKALL: u32 = NR_LINUX + 149;
/// `__NR_vhangup`: `__NR_Linux + 150`.
pub const NR_VHANGUP: u32 = NR_LINUX + 150;
/// `__NR_pivot_root`: `__NR_Linux + 151`.
pub const NR_PIVOT_ROOT: u32 = NR_LINUX + 151;
/// `__NR__sysctl`: `__NR_Linux + 152`.
pub const NR__SYSCTL: u32 = NR_LINUX + 152;
/// `__NR_prctl`: `__NR_Linux + 153`.
pub const NR_PRCTL: u32 = NR_LINUX + 153;
/// `__NR_adjtimex`: `__NR_Linux + 154`.
pub const NR_ADJTIMEX: u32 = NR_LINUX + 154;
/// `__NR_setrlimit`: `__NR_Linux + 155`.
pub const NR_SETRLIMIT: u32 = NR_LINUX + 155;
/// `__NR_chroot`: `__NR_Linux + 156`.
pub const NR_CHROOT: u32 = NR_LINUX + 156;
/// `__NR_sync`: `__NR_Linux + 157`.
pub const NR_SYNC: u32 = NR_LINUX + 157;
/// `__NR_acct`: `__NR_Linux + 158`.
pub const NR_ACCT: u32 = NR_LINUX + 158;
/// `__NR_settimeofday`: `__NR_Linux + 159`.
pub const NR_SETTIMEOFDAY: u32 = NR_LINUX + 159;
/// `__NR_mount`: `__NR_Linux + 160`.
pub const NR_MOUNT: u32 = NR_LINUX + 160;
/// `__NR_umount2`: `__NR_Linux + 161`.
pub const NR_UMOUNT2: u32 = NR_LINUX + 161;
/// `__NR_swapon`: `__NR_Linux + 162`.
pub const NR_SWAPON: u32 = NR_LINUX + 162;
/// `__NR_swapoff`: `__NR_Linux + 163`.
pub const NR_SWAPOFF: u32 = NR_LINUX + 163;
/// `__NR_reboot`: `__NR_Linux + 164`.
pub const NR_REBOOT: u32 = NR_LINUX + 164;
/// `__NR_sethostname`: `__NR_Linux + 165`.
pub const NR_SETHOSTNAME: u32 = NR_LINUX + 165;
/// `__NR_setdomainname`: `__NR_Linux + 166`.
pub const NR_SETDOMAINNAME: u32 = NR_LINUX + 166;
/// `__NR_create_module`: `__NR_Linux + 167`.
pub const NR_CREATE_MODULE: u32 = NR_LINUX + 167;
/// `__NR_init_module`: `__NR_Linux + 168`.
pub const NR_INIT_MODULE: u32 = NR_LINUX + 168;
/// `__NR_delete_module`: `__NR_Linux + 169`.
pub const NR_DELETE_MODULE: u32 = NR_LINUX + 169;
/// `__NR_get_kernel_syms`: `__NR_Linux + 170`.
pub const NR_GET_KERNEL_SYMS: u32 = NR_LINUX + 170;
/// `__NR_query_module`: `__NR_Linux + 171`.
pub const NR_QUERY_MODULE: u32 = NR_LINUX + 171;
/// `__NR_quotactl`: `__NR_Linux + 172`.
pub const NR_QUOTACTL: u32 = NR_LINUX + 172;
/// `__NR_nfsservctl`: `__NR_Linux + 173`.
pub const NR_NFSSERVCTL: u32 = NR_LINUX + 173;
/// `__NR_getpmsg`: `__NR_Linux + 174`.
pub const NR_GETPMSG: u32 = NR_LINUX + 174;
/// `__NR_putpmsg`: `__NR_Linux + 175`.
pub const NR_PUTPMSG: u32 = NR_LINUX + 175;
/// `__NR_afs_syscall`: `__NR_Linux + 176`.
pub const NR_AFS_SYSCALL: u32 = NR_LINUX + 176;
/// `__NR_reserved177`: `__NR_Linux + 177`.
pub const NR_RESERVED177: u32 = NR_LINUX + 177;
/// `__NR_gettid`: `__NR_Linux + 178`.
pub const NR_GETTID: u32 = NR_LINUX + 178;
/// `__NR_readahead`: `__NR_Linux + 179`.
pub const NR_READAHEAD: u32 = NR_LINUX + 179;
/// `__NR_setxattr`: `__NR_Linux + 180`.
pub const NR_SETXATTR: u32 = NR_LINUX + 180;
/// `__NR_lsetxattr`: `__NR_Linux + 181`.
pub const NR_LSETXATTR: u32 = NR_LINUX + 181;
/// `__NR_fsetxattr`: `__NR_Linux + 182`.
pub const NR_FSETXATTR: u32 = NR_LINUX + 182;
/// `__NR_getxattr`: `__NR_Linux + 183`.
pub const NR_GETXATTR: u32 = NR_LINUX + 183;
/// `__NR_lgetxattr`: `__NR_Linux + 184`.
pub const NR_LGETXATTR: u32 = NR_LINUX + 184;
/// `__NR_fgetxattr`: `__NR_Linux + 185`.
pub const NR_FGETXATTR: u32 = NR_LINUX + 185;
/// `__NR_listxattr`: `__NR_Linux + 186`.
pub const NR_LISTXATTR: u32 = NR_LINUX + 186;
/// `__NR_llistxattr`: `__NR_Linux + 187`.
pub const NR_LLISTXATTR: u32 = NR_LINUX + 187;
/// `__NR_flistxattr`: `__NR_Linux + 188`.
pub const NR_FLISTXATTR: u32 = NR_LINUX + 188;
/// `__NR_removexattr`: `__NR_Linux + 189`.
pub const NR_REMOVEXATTR: u32 = NR_LINUX + 189;
/// `__NR_lremovexattr`: `__NR_Linux + 190`.
pub const NR_LREMOVEXATTR: u32 = NR_LINUX + 190;
/// `__NR_fremovexattr`: `__NR_Linux + 191`.
pub const NR_FREMOVEXATTR: u32 = NR_LINUX + 191;
/// `__NR_tkill`: `__NR_Linux + 192`.
pub const NR_TKILL: u32 = NR_LINUX + 192;
/// `__NR_reserved193`: `__NR_Linux + 193`.
pub const NR_RESERVED193: u32 = NR_LINUX + 193;
/// `__NR_futex`: `__NR_Linux + 194`.
pub const NR_FUTEX: u32 = NR_LINUX + 194;
/// `__NR_sched_setaffinity`: `__NR_Linux + 195`.
pub const NR_SCHED_SETAFFINITY: u32 = NR_LINUX + 195;
/// `__NR_sched_getaffinity`: `__NR_Linux + 196`.
pub const NR_SCHED_GETAFFINITY: u32 = NR_LINUX + 196;
/// `__NR_cacheflush`: `__NR_Linux + 197`.
pub const NR_CACHEFLUSH: u32 = NR_LINUX + 197;
/// `__NR_cachectl`: `__NR_Linux + 198`.
pub const NR_CACHECTL: u32 = NR_LINUX + 198;
/// `__NR_sysmips`: `__NR_Linux + 199`.
pub const NR_SYSMIPS: u32 = NR_LINUX + 199;
/// `__NR_io_setup`: `__NR_Linux + 200`.
pub const NR_IO_SETUP: u32 = NR_LINUX + 200;
/// `__NR_io_destroy`: `__NR_Linux + 201`.
pub const NR_IO_DESTROY: u32 = NR_LINUX + 201;
/// `__NR_io_getevents`: `__NR_Linux + 202`.
pub const NR_IO_GETEVENTS: u32 = NR_LINUX + 202;
/// `__NR_io_submit`: `__NR_Linux + 203`.
pub const NR_IO_SUBMIT: u32 = NR_LINUX + 203;
/// `__NR_io_cancel`: `__NR_Linux + 204`.
pub const NR_IO_CANCEL: u32 = NR_LINUX + 204;
/// `__NR_exit_group`: `__NR_Linux + 205`.
pub const NR_EXIT_GROUP: u32 = NR_LINUX + 205;
/// `__NR_lookup_dcookie`: `__NR_Linux + 206`.
pub const NR_LOOKUP_DCOOKIE: u32 = NR_LINUX + 206;
/// `__NR_epoll_create`: `__NR_Linux + 207`.
pub const NR_EPOLL_CREATE: u32 = NR_LINUX + 207;
/// `__NR_epoll_ctl`: `__NR_Linux + 208`.
pub const NR_EPOLL_CTL: u32 = NR_LINUX + 208;
/// `__NR_epoll_wait`: `__NR_Linux + 209`.
pub const NR_EPOLL_WAIT: u32 = NR_LINUX + 209;
/// `__NR_remap_file_pages`: `__NR_Linux + 210`.
pub const NR_REMAP_FILE_PAGES: u32 = NR_LINUX + 210;
/// `__NR_rt_sigreturn`: `__NR_Linux + 211`.
pub const NR_RT_SIGRETURN: u32 = NR_LINUX + 211;
/// `__NR_set_tid_address`: `__NR_Linux + 212`.
pub const NR_SET_TID_ADDRESS: u32 = NR_LINUX + 212;
/// `__NR_restart_syscall`: `__NR_Linux + 213`.
pub const NR_RESTART_SYSCALL: u32 = NR_LINUX + 213;
/// `__NR_semtimedop`: `__NR_Linux + 214`.
pub const NR_SEMTIMEDOP: u32 = NR_LINUX + 214;
/// `__NR_fadvise64`: `__NR_Linux + 215`.
pub const NR_FADVISE64: u32 = NR_LINUX + 215;
/// `__NR_timer_create`: `__NR_Linux + 216`.
pub const NR_TIMER_CREATE: u32 = NR_LINUX + 216;
/// `__NR_timer_settime`: `__NR_Linux + 217`.
pub const NR_TIMER_SETTIME: u32 = NR_LINUX + 217;
/// `__NR_timer_gettime`: `__NR_Linux + 218`.
pub const NR_TIMER_GETTIME: u32 = NR_LINUX + 218;
/// `__NR_timer_getoverrun`: `__NR_Linux + 219`.
pub const NR_TIMER_GETOVERRUN: u32 = NR_LINUX + 219;
/// `__NR_timer_delete`: `__NR_Linux + 220`.
pub const NR_TIMER_DELETE: u32 = NR_LINUX + 220;
/// `__NR_clock_settime`: `__NR_Linux + 221`.
pub const NR_CLOCK_SETTIME: u32 = NR_LINUX + 221;
/// `__NR_clock_gettime`: `__NR_Linux + 222`.
pub const NR_CLOCK_GETTIME: u32 = NR_LINUX + 222;
/// `__NR_clock_getres`: `__NR_Linux + 223`.
pub const NR_CLOCK_GETRES: u32 = NR_LINUX + 223;
/// `__NR_clock_nanosleep`: `__NR_Linux + 224`.
pub const NR_CLOCK_NANOSLEEP: u32 = NR_LINUX + 224;
/// `__NR_tgkill`: `__NR_Linux + 225`.
pub const NR_TGKILL: u32 = NR_LINUX + 225;
/// `__NR_utimes`: `__NR_Linux + 226`.
pub const NR_UTIMES: u32 = NR_LINUX + 226;
/// `__NR_mbind`: `__NR_Linux + 227`.
pub const NR_MBIND: u32 = NR_LINUX + 227;
/// `__NR_get_mempolicy`: `__NR_Linux + 228`.
pub const NR_GET_MEMPOLICY: u32 = NR_LINUX + 228;
/// `__NR_set_mempolicy`: `__NR_Linux + 229`.
pub const NR_SET_MEMPOLICY: u32 = NR_LINUX + 229;
/// `__NR_mq_open`: `__NR_Linux + 230`.
pub const NR_MQ_OPEN: u32 = NR_LINUX + 230;
/// `__NR_mq_unlink`: `__NR_Linux + 231`.
pub const NR_MQ_UNLINK: u32 = NR_LINUX + 231;
/// `__NR_mq_timedsend`: `__NR_Linux + 232`.
pub const NR_MQ_TIMEDSEND: u32 = NR_LINUX + 232;
/// `__NR_mq_timedreceive`: `__NR_Linux + 233`.
pub const NR_MQ_TIMEDRECEIVE: u32 = NR_LINUX + 233;
/// `__NR_mq_notify`: `__NR_Linux + 234`.
pub const NR_MQ_NOTIFY: u32 = NR_LINUX + 234;
/// `__NR_mq_getsetattr`: `__NR_Linux + 235`.
pub const NR_MQ_GETSETATTR: u32 = NR_LINUX + 235;
/// `__NR_vserver`: `__NR_Linux + 236`.
pub const NR_VSERVER: u32 = NR_LINUX + 236;
/// `__NR_waitid`: `__NR_Linux + 237`.
pub const NR_WAITID: u32 = NR_LINUX + 237;
/// `__NR_add_key`: `__NR_Linux + 239`.
pub const NR_ADD_KEY: u32 = NR_LINUX + 239;
/// `__NR_request_key`: `__NR_Linux + 240`.
pub const NR_REQUEST_KEY: u32 = NR_LINUX + 240;
/// `__NR_keyctl`: `__NR_Linux + 241`.
pub const NR_KEYCTL: u32 = NR_LINUX + 241;
/// `__NR_set_thread_area`: `__NR_Linux + 242`.
pub const NR_SET_THREAD_AREA: u32 = NR_LINUX + 242;
/// `__NR_inotify_init`: `__NR_Linux + 243`.
pub const NR_INOTIFY_INIT: u32 = NR_LINUX + 243;
/// `__NR_inotify_add_watch`: `__NR_Linux + 244`.
pub const NR_INOTIFY_ADD_WATCH: u32 = NR_LINUX + 244;
/// `__NR_inotify_rm_watch`: `__NR_Linux + 245`.
pub const NR_INOTIFY_RM_WATCH: u32 = NR_LINUX + 245;
/// `__NR_migrate_pages`: `__NR_Linux + 246`.
pub const NR_MIGRATE_PAGES: u32 = NR_LINUX + 246;
/// `__NR_openat`: `__NR_Linux + 247`.
pub const NR_OPENAT: u32 = NR_LINUX + 247;
/// `__NR_mkdirat`: `__NR_Linux + 248`.
pub const NR_MKDIRAT: u32 = NR_LINUX + 248;
/// `__NR_mknodat`: `__NR_Linux + 249`.
pub const NR_MKNODAT: u32 = NR_LINUX + 249;
/// `__NR_fchownat`: `__NR_Linux + 250`.
pub const NR_FCHOWNAT: u32 = NR_LINUX + 250;
/// `__NR_futimesat`: `__NR_Linux + 251`.
pub const NR_FUTIMESAT: u32 = NR_LINUX + 251;
/// `__NR_newfstatat`: `__NR_Linux + 252`.
pub const NR_NEWFSTATAT: u32 = NR_LINUX + 252;
/// `__NR_unlinkat`: `__NR_Linux + 253`.
pub const NR_UNLINKAT: u32 = NR_LINUX + 253;
/// `__NR_renameat`: `__NR_Linux + 254`.
pub const NR_RENAMEAT: u32 = NR_LINUX + 254;
/// `__NR_linkat`: `__NR_Linux + 255`.
pub const NR_LINKAT: u32 = NR_LINUX + 255;
/// `__NR_symlinkat`: `__NR_Linux + 256`.
pub const NR_SYMLINKAT: u32 = NR_LINUX + 256;
/// `__NR_readlinkat`: `__NR_Linux + 257`.
pub const NR_READLINKAT: u32 = NR_LINUX + 257;
/// `__NR_fchmodat`: `__NR_Linux + 258`.
pub const NR_FCHMODAT: u32 = NR_LINUX + 258;
/// `__NR_faccessat`: `__NR_Linux + 259`.
pub const NR_FACCESSAT: u32 = NR_LINUX + 259;
/// `__NR_pselect6`: `__NR_Linux + 260`.
pub const NR_PSELECT6: u32 = NR_LINUX + 260;
/// `__NR_ppoll`: `__NR_Linux + 261`.
pub const NR_PPOLL: u32 = NR_LINUX + 261;
/// `__NR_unshare`: `__NR_Linux + 262`.
pub const NR_UNSHARE: u32 = NR_LINUX + 262;
/// `__NR_splice`: `__NR_Linux + 263`.
pub const NR_SPLICE: u32 = NR_LINUX + 263;
/// `__NR_sync_file_range`: `__NR_Linux + 264`.
pub const NR_SYNC_FILE_RANGE: u32 = NR_LINUX + 264;
/// `__NR_tee`: `__NR_Linux + 265`.
pub const NR_TEE: u32 = NR_LINUX + 265;
/// `__NR_vmsplice`: `__NR_Linux + 266`.
pub const NR_VMSPLICE: u32 = NR_LINUX + 266;
/// `__NR_move_pages`: `__NR_Linux + 267`.
pub const NR_MOVE_PAGES: u32 = NR_LINUX + 267;
/// `__NR_set_robust_list`: `__NR_Linux + 268`.
pub const NR_SET_ROBUST_LIST: u32 = NR_LINUX + 268;
/// `__NR_get_robust_list`: `__NR_Linux + 269`.
pub const NR_GET_ROBUST_LIST: u32 = NR_LINUX + 269;
/// `__NR_kexec_load`: `__NR_Linux + 270`.
pub const NR_KEXEC_LOAD: u32 = NR_LINUX + 270;
/// `__NR_getcpu`: `__NR_Linux + 271`.
pub const NR_GETCPU: u32 = NR_LINUX + 271;
/// `__NR_epoll_pwait`: `__NR_Linux + 272`.
pub const NR_EPOLL_PWAIT: u32 = NR_LINUX + 272;
/// `__NR_ioprio_set`: `__NR_Linux + 273`.
pub const NR_IOPRIO_SET: u32 = NR_LINUX + 273;
/// `__NR_ioprio_get`: `__NR_Linux + 274`.
pub const NR_IOPRIO_GET: u32 = NR_LINUX + 274;
/// `__NR_utimensat`: `__NR_Linux + 275`.
pub const NR_UTIMENSAT: u32 = NR_LINUX + 275;
/// `__NR_signalfd`: `__NR_Linux + 276`.
pub const NR_SIGNALFD: u32 = NR_LINUX + 276;
/// `__NR_timerfd`: `__NR_Linux + 277`.
pub const NR_TIMERFD: u32 = NR_LINUX + 277;
/// `__NR_eventfd`: `__NR_Linux + 278`.
pub const NR_EVENTFD: u32 = NR_LINUX + 278;
/// `__NR_fallocate`: `__NR_Linux + 279`.
pub const NR_FALLOCATE: u32 = NR_LINUX + 279;
/// `__NR_timerfd_create`: `__NR_Linux + 280`.
pub const NR_TIMERFD_CREATE: u32 = NR_LINUX + 280;
/// `__NR_timerfd_gettime`: `__NR_Linux + 281`.
pub const NR_TIMERFD_GETTIME: u32 = NR_LINUX + 281;
/// `__NR_timerfd_settime`: `__NR_Linux + 282`.
pub const NR_TIMERFD_SETTIME: u32 = NR_LINUX + 282;
/// `__NR_signalfd4`: `__NR_Linux + 283`.
pub const NR_SIGNALFD4: u32 = NR_LINUX + 283;
/// `__NR_eventfd2`: `__NR_Linux + 284`.
pub const NR_EVENTFD2: u32 = NR_LINUX + 284;
/// `__NR_epoll_create1`: `__NR_Linux + 285`.
pub const NR_EPOLL_CREATE1: u32 = NR_LINUX + 285;
/// `__NR_dup3`: `__NR_Linux + 286`.
pub const NR_DUP3: u32 = NR_LINUX + 286;
/// `__NR_pipe2`: `__NR_Linux + 287`.
pub const NR_PIPE2: u32 = NR_LINUX + 287;
/// `__NR_inotify_init1`: `__NR_Linux + 288`.
pub const NR_INOTIFY_INIT1: u32 = NR_LINUX + 288;
/// `__NR_preadv`: `__NR_Linux + 289`.
pub const NR_PREADV: u32 = NR_LINUX + 289;
/// `__NR_pwritev`: `__NR_Linux + 290`.
pub const NR_PWRITEV: u32 = NR_LINUX + 290;
/// `__NR_rt_tgsigqueueinfo`: `__NR_Linux + 291`.
pub const NR_RT_TGSIGQUEUEINFO: u32 = NR_LINUX + 291;
/// `__NR_perf_event_open`: `__NR_Linux + 292`.
pub const NR_PERF_EVENT_OPEN: u32 = NR_LINUX + 292;
/// `__NR_accept4`: `__NR_Linux + 293`.
pub const NR_ACCEPT4: u32 = NR_LINUX + 293;
/// `__NR_recvmmsg`: `__NR_Linux + 294`.
pub const NR_RECVMMSG: u32 = NR_LINUX + 294;
/// `__NR_fanotify_init`: `__NR_Linux + 295`.
pub const NR_FANOTIFY_INIT: u32 = NR_LINUX + 295;
/// `__NR_fanotify_mark`: `__NR_Linux + 296`.
pub const NR_FANOTIFY_MARK: u32 = NR_LINUX + 296;
/// `__NR_prlimit64`: `__NR_Linux + 297`.
pub const NR_PRLIMIT64: u32 = NR_LINUX + 297;
/// `__NR_name_to_handle_at`: `__NR_Linux + 298`.
pub const NR_NAME_TO_HANDLE_AT: u32 = NR_LINUX + 298;
/// `__NR_open_by_handle_at`: `__NR_Linux + 299`.
pub const NR_OPEN_BY_HANDLE_AT: u32 = NR_LINUX + 299;
/// `__NR_clock_adjtime`: `__NR_Linux + 300`.
pub const NR_CLOCK_ADJTIME: u32 = NR_LINUX + 300;
/// `__NR_syncfs`: `__NR_Linux + 301`.
pub const NR_SYNCFS: u32 = NR_LINUX + 301;
/// `__NR_sendmmsg`: `__NR_Linux + 302`.
pub const NR_SENDMMSG: u32 = NR_LINUX + 302;
/// `__NR_setns`: `__NR_Linux + 303`.
pub const NR_SETNS: u32 = NR_LINUX + 303;
/// `__NR_process_vm_readv`: `__NR_Linux + 304`.
pub const NR_PROCESS_VM_READV: u32 = NR_LINUX + 304;
/// `__NR_process_vm_writev`: `__NR_Linux + 305`.
pub const NR_PROCESS_VM_WRITEV: u32 = NR_LINUX + 305;
/// `__NR_kcmp`: `__NR_Linux + 306`.
pub const NR_KCMP: u32 = NR_LINUX + 306;
/// `__NR_finit_module`: `__NR_Linux + 307`.
pub const NR_FINIT_MODULE: u32 = NR_LINUX + 307;
/// `__NR_getdents64`: `__NR_Linux + 308`.
pub const NR_GETDENTS64: u32 = NR_LINUX + 308;
/// `__NR_sched_setattr`: `__NR_Linux + 309`.
pub const NR_SCHED_SETATTR: u32 = NR_LINUX + 309;
/// `__NR_sched_getattr`: `__NR_Linux + 310`.
pub const NR_SCHED_GETATTR: u32 = NR_LINUX + 310;
/// `__NR_renameat2`: `__NR_Linux + 311`.
pub const NR_RENAMEAT2: u32 = NR_LINUX + 311;
/// `__NR_seccomp`: `__NR_Linux + 312`.
pub const NR_SECCOMP: u32 = NR_LINUX + 312;
/// `__NR_getrandom`: `__NR_Linux + 313`.
pub const NR_GETRANDOM: u32 = NR_LINUX + 313;
/// `__NR_memfd_create`: `__NR_Linux + 314`.
pub const NR_MEMFD_CREATE: u32 = NR_LINUX + 314;
/// `__NR_bpf`: `__NR_Linux + 315`.
pub const NR_BPF: u32 = NR_LINUX + 315;
/// `__NR_execveat`: `__NR_Linux + 316`.
pub const NR_EXECVEAT: u32 = NR_LINUX + 316;
/// `__NR_userfaultfd`: `__NR_Linux + 317`.
pub const NR_USERFAULTFD: u32 = NR_LINUX + 317;
/// `__NR_membarrier`: `__NR_Linux + 318`.
pub const NR_MEMBARRIER: u32 = NR_LINUX + 318;
/// `__NR_mlock2`: `__NR_Linux + 319`.
pub const NR_MLOCK2: u32 = NR_LINUX + 319;
/// `__NR_copy_file_range`: `__NR_Linux + 320`.
pub const NR_COPY_FILE_RANGE: u32 = NR_LINUX + 320;
/// `__NR_preadv2`: `__NR_Linux + 321`.
pub const NR_PREADV2: u32 = NR_LINUX + 321;
/// `__NR_pwritev2`: `__NR_Linux + 322`.
pub const NR_PWRITEV2: u32 = NR_LINUX + 322;
/// `__NR_pkey_mprotect`: `__NR_Linux + 323`.
pub const NR_PKEY_MPROTECT: u32 = NR_LINUX + 323;
/// `__NR_pkey_alloc`: `__NR_Linux + 324`.
pub const NR_PKEY_ALLOC: u32 = NR_LINUX + 324;
/// `__NR_pkey_free`: `__NR_Linux + 325`.
pub const NR_PKEY_FREE: u32 = NR_LINUX + 325;
/// `__NR_statx`: `__NR_Linux + 326`.
pub const NR_STATX: u32 = NR_LINUX + 326;
/// `__NR_rseq`: `__NR_Linux + 327`.
pub const NR_RSEQ: u32 = NR_LINUX + 327;
/// `__NR_io_pgetevents`: `__NR_Linux + 328`.
pub const NR_IO_PGETEVENTS: u32 = NR_LINUX + 328;
/// `__NR_pidfd_send_signal`: `__NR_Linux + 424`.
pub const NR_PIDFD_SEND_SIGNAL: u32 = NR_LINUX + 424;
/// `__NR_io_uring_setup`: `__NR_Linux + 425`.
pub const NR_IO_URING_SETUP: u32 = NR_LINUX + 425;
/// `__NR_io_uring_enter`: `__NR_Linux + 426`.
pub const NR_IO_URING_ENTER: u32 = NR_LINUX + 426;
/// `__NR_io_uring_register`: `__NR_Linux + 427`.
pub const NR_IO_URING_REGISTER: u32 = NR_LINUX + 427;
/// `__NR_open_tree`: `__NR_Linux + 428`.
pub const NR_OPEN_TREE: u32 = NR_LINUX + 428;
/// `__NR_move_mount`: `__NR_Linux + 429`.
pub const NR_MOVE_MOUNT: u32 = NR_LINUX + 429;
/// `__NR_fsopen`: `__NR_Linux + 430`.
pub const NR_FSOPEN: u32 = NR_LINUX + 430;
/// `__NR_fsconfig`: `__NR_Linux + 431`.
pub const NR_FSCONFIG: u32 = NR_LINUX + 431;
/// `__NR_fsmount`: `__NR_Linux + 432`.
pub const NR_FSMOUNT: u32 = NR_LINUX + 432;
/// `__NR_fspick`: `__NR_Linux + 433`.
pub const NR_FSPICK: u32 = NR_LINUX + 433;
/// `__NR_pidfd_open`: `__NR_Linux + 434`.
pub const NR_PIDFD_OPEN: u32 = NR_LINUX + 434;
/// `__NR_clone3`: `__NR_Linux + 435`.
pub const NR_CLONE3: u32 = NR_LINUX + 435;
/// `__NR_close_range`: `__NR_Linux + 436`.
pub const NR_CLOSE_RANGE: u32 = NR_LINUX + 436;
/// `__NR_openat2`: `__NR_Linux + 437`.
pub const NR_OPENAT2: u32 = NR_LINUX + 437;
/// `__NR_pidfd_getfd`: `__NR_Linux + 438`.
pub const NR_PIDFD_GETFD: u32 = NR_LINUX + 438;
/// `__NR_faccessat2`: `__NR_Linux + 439`.
pub const NR_FACCESSAT2: u32 = NR_LINUX + 439;
/// `__NR_process_madvise`: `__NR_Linux + 440`.
pub const NR_PROCESS_MADVISE: u32 = NR_LINUX + 440;
/// `__NR_epoll_pwait2`: `__NR_Linux + 441`.
pub const NR_EPOLL_PWAIT2: u32 = NR_LINUX + 441;
/// `__NR_mount_setattr`: `__NR_Linux + 442`.
pub const NR_MOUNT_SETATTR: u32 = NR_LINUX + 442;
/// `__NR_landlock_create_ruleset`: `__NR_Linux + 444`.
pub const NR_LANDLOCK_CREATE_RULESET: u32 = NR_LINUX + 444;
/// `__NR_landlock_add_rule`: `__NR_Linux + 445`.
pub const NR_LANDLOCK_ADD_RULE: u32 = NR_LINUX + 445;
/// `__NR_landlock_restrict_self`: `__NR_Linux + 446`.
pub const NR_LANDLOCK_RESTRICT_SELF: u32 = NR_LINUX + 446;
/// `__NR_process_mrelease`: `__NR_Linux + 448`.
pub const NR_PROCESS_MRELEASE: u32 = NR_LINUX + 448;
/// `__NR_futex_waitv`: `__NR_Linux + 449`.
pub const NR_FUTEX_WAITV: u32 = NR_LINUX + 449;
/// `__NR_set_mempolicy_home_node`: `__NR_Linux + 450`.
pub const NR_SET_MEMPOLICY_HOME_NODE: u32 = NR_LINUX + 450;
/// `__NR_cachestat`: `__NR_Linux + 451`.
pub const NR_CACHESTAT: u32 = NR_LINUX + 451;
/// `__NR_fchmodat2`: `__NR_Linux + 452`.
pub const NR_FCHMODAT2: u32 = NR_LINUX + 452;
/// `__NR_map_shadow_stack`: `__NR_Linux + 453`.
pub const NR_MAP_SHADOW_STACK: u32 = NR_LINUX + 453;
/// `__NR_futex_wake`: `__NR_Linux + 454`.
pub const NR_FUTEX_WAKE: u32 = NR_LINUX + 454;
/// `__NR_futex_wait`: `__NR_Linux + 455`.
pub const NR_FUTEX_WAIT: u32 = NR_LINUX + 455;
/// `__NR_futex_requeue`: `__NR_Linux + 456`.
pub const NR_FUTEX_REQUEUE: u32 = NR_LINUX + 456;
/// `__NR_statmount`: `__NR_Linux + 457`.
pub const NR_STATMOUNT: u32 = NR_LINUX + 457;
/// `__NR_listmount`: `__NR_Linux + 458`.
pub const NR_LISTMOUNT: u32 = NR_LINUX + 458;
/// `__NR_lsm_get_self_attr`: `__NR_Linux + 459`.
pub const NR_LSM_GET_SELF_ATTR: u32 = NR_LINUX + 459;
/// `__NR_lsm_set_self_attr`: `__NR_Linux + 460`.
pub const NR_LSM_SET_SELF_ATTR: u32 = NR_LINUX + 460;
/// `__NR_lsm_list_modules`: `__NR_Linux + 461`.
pub const NR_LSM_LIST_MODULES: u32 = NR_LINUX + 461;
/// `__NR_mseal`: `__NR_Linux + 462`.
pub const NR_MSEAL: u32 = NR_LINUX + 462;
