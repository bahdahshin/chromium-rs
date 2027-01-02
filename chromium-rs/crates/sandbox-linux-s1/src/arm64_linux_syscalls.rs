// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/arm64_linux_syscalls.h`.
//!
//! The C++ header gives each system call number a fallback `#define`, used when
//! the system headers do not have it. Here each one is a constant, with the
//! `__NR_` prefix dropped and the name in upper case: `__NR_io_setup` is
//! [`NR_IO_SETUP`]. The values are the ones in the C++ file, in the same order.

pub const NR_IO_SETUP: i32 = 0;
pub const NR_IO_DESTROY: i32 = 1;
pub const NR_IO_SUBMIT: i32 = 2;
pub const NR_IO_CANCEL: i32 = 3;
pub const NR_IO_GETEVENTS: i32 = 4;
pub const NR_SETXATTR: i32 = 5;
pub const NR_LSETXATTR: i32 = 6;
pub const NR_FSETXATTR: i32 = 7;
pub const NR_GETXATTR: i32 = 8;
pub const NR_LGETXATTR: i32 = 9;
pub const NR_FGETXATTR: i32 = 10;
pub const NR_LISTXATTR: i32 = 11;
pub const NR_LLISTXATTR: i32 = 12;
pub const NR_FLISTXATTR: i32 = 13;
pub const NR_REMOVEXATTR: i32 = 14;
pub const NR_LREMOVEXATTR: i32 = 15;
pub const NR_FREMOVEXATTR: i32 = 16;
pub const NR_GETCWD: i32 = 17;
pub const NR_LOOKUP_DCOOKIE: i32 = 18;
pub const NR_EVENTFD2: i32 = 19;
pub const NR_EPOLL_CREATE1: i32 = 20;
pub const NR_EPOLL_CTL: i32 = 21;
pub const NR_EPOLL_PWAIT: i32 = 22;
pub const NR_DUP: i32 = 23;
pub const NR_DUP3: i32 = 24;
pub const NR_FCNTL: i32 = 25;
pub const NR_INOTIFY_INIT1: i32 = 26;
pub const NR_INOTIFY_ADD_WATCH: i32 = 27;
pub const NR_INOTIFY_RM_WATCH: i32 = 28;
pub const NR_IOCTL: i32 = 29;
pub const NR_IOPRIO_SET: i32 = 30;
pub const NR_IOPRIO_GET: i32 = 31;
pub const NR_FLOCK: i32 = 32;
pub const NR_MKNODAT: i32 = 33;
pub const NR_MKDIRAT: i32 = 34;
pub const NR_UNLINKAT: i32 = 35;
pub const NR_SYMLINKAT: i32 = 36;
pub const NR_LINKAT: i32 = 37;
pub const NR_RENAMEAT: i32 = 38;
pub const NR_UMOUNT2: i32 = 39;
pub const NR_MOUNT: i32 = 40;
pub const NR_PIVOT_ROOT: i32 = 41;
pub const NR_NFSSERVCTL: i32 = 42;
pub const NR_STATFS: i32 = 43;
pub const NR_FSTATFS: i32 = 44;
pub const NR_TRUNCATE: i32 = 45;
pub const NR_FTRUNCATE: i32 = 46;
pub const NR_FALLOCATE: i32 = 47;
pub const NR_FACCESSAT: i32 = 48;
pub const NR_CHDIR: i32 = 49;
pub const NR_FCHDIR: i32 = 50;
pub const NR_CHROOT: i32 = 51;
pub const NR_FCHMOD: i32 = 52;
pub const NR_FCHMODAT: i32 = 53;
pub const NR_FCHOWNAT: i32 = 54;
pub const NR_FCHOWN: i32 = 55;
pub const NR_OPENAT: i32 = 56;
pub const NR_CLOSE: i32 = 57;
pub const NR_VHANGUP: i32 = 58;
pub const NR_PIPE2: i32 = 59;
pub const NR_QUOTACTL: i32 = 60;
pub const NR_GETDENTS64: i32 = 61;
pub const NR_LSEEK: i32 = 62;
pub const NR_READ: i32 = 63;
pub const NR_WRITE: i32 = 64;
pub const NR_READV: i32 = 65;
pub const NR_WRITEV: i32 = 66;
pub const NR_PREAD64: i32 = 67;
pub const NR_PWRITE64: i32 = 68;
pub const NR_PREADV: i32 = 69;
pub const NR_PWRITEV: i32 = 70;
pub const NR_SENDFILE: i32 = 71;
pub const NR_PSELECT6: i32 = 72;
pub const NR_PPOLL: i32 = 73;
pub const NR_SIGNALFD4: i32 = 74;
pub const NR_VMSPLICE: i32 = 75;
pub const NR_SPLICE: i32 = 76;
pub const NR_TEE: i32 = 77;
pub const NR_READLINKAT: i32 = 78;
pub const NR_NEWFSTATAT: i32 = 79;
pub const NR_FSTAT: i32 = 80;
pub const NR_SYNC: i32 = 81;
pub const NR_FSYNC: i32 = 82;
pub const NR_FDATASYNC: i32 = 83;
pub const NR_SYNC_FILE_RANGE: i32 = 84;
pub const NR_TIMERFD_CREATE: i32 = 85;
pub const NR_TIMERFD_SETTIME: i32 = 86;
pub const NR_TIMERFD_GETTIME: i32 = 87;
pub const NR_UTIMENSAT: i32 = 88;
pub const NR_ACCT: i32 = 89;
pub const NR_CAPGET: i32 = 90;
pub const NR_CAPSET: i32 = 91;
pub const NR_PERSONALITY: i32 = 92;
pub const NR_EXIT: i32 = 93;
pub const NR_EXIT_GROUP: i32 = 94;
pub const NR_WAITID: i32 = 95;
pub const NR_SET_TID_ADDRESS: i32 = 96;
pub const NR_UNSHARE: i32 = 97;
pub const NR_FUTEX: i32 = 98;
pub const NR_SET_ROBUST_LIST: i32 = 99;
pub const NR_GET_ROBUST_LIST: i32 = 100;
pub const NR_NANOSLEEP: i32 = 101;
pub const NR_GETITIMER: i32 = 102;
pub const NR_SETITIMER: i32 = 103;
pub const NR_KEXEC_LOAD: i32 = 104;
pub const NR_INIT_MODULE: i32 = 105;
pub const NR_DELETE_MODULE: i32 = 106;
pub const NR_TIMER_CREATE: i32 = 107;
pub const NR_TIMER_GETTIME: i32 = 108;
pub const NR_TIMER_GETOVERRUN: i32 = 109;
pub const NR_TIMER_SETTIME: i32 = 110;
pub const NR_TIMER_DELETE: i32 = 111;
pub const NR_CLOCK_SETTIME: i32 = 112;
pub const NR_CLOCK_GETTIME: i32 = 113;
pub const NR_CLOCK_GETRES: i32 = 114;
pub const NR_CLOCK_NANOSLEEP: i32 = 115;
pub const NR_SYSLOG: i32 = 116;
pub const NR_PTRACE: i32 = 117;
pub const NR_SCHED_SETPARAM: i32 = 118;
pub const NR_SCHED_SETSCHEDULER: i32 = 119;
pub const NR_SCHED_GETSCHEDULER: i32 = 120;
pub const NR_SCHED_GETPARAM: i32 = 121;
pub const NR_SCHED_SETAFFINITY: i32 = 122;
pub const NR_SCHED_GETAFFINITY: i32 = 123;
pub const NR_SCHED_YIELD: i32 = 124;
pub const NR_SCHED_GET_PRIORITY_MAX: i32 = 125;
pub const NR_SCHED_GET_PRIORITY_MIN: i32 = 126;
pub const NR_SCHED_RR_GET_INTERVAL: i32 = 127;
pub const NR_RESTART_SYSCALL: i32 = 128;
pub const NR_KILL: i32 = 129;
pub const NR_TKILL: i32 = 130;
pub const NR_TGKILL: i32 = 131;
pub const NR_SIGALTSTACK: i32 = 132;
pub const NR_RT_SIGSUSPEND: i32 = 133;
pub const NR_RT_SIGACTION: i32 = 134;
pub const NR_RT_SIGPROCMASK: i32 = 135;
pub const NR_RT_SIGPENDING: i32 = 136;
pub const NR_RT_SIGTIMEDWAIT: i32 = 137;
pub const NR_RT_SIGQUEUEINFO: i32 = 138;
pub const NR_RT_SIGRETURN: i32 = 139;
pub const NR_SETPRIORITY: i32 = 140;
pub const NR_GETPRIORITY: i32 = 141;
pub const NR_REBOOT: i32 = 142;
pub const NR_SETREGID: i32 = 143;
pub const NR_SETGID: i32 = 144;
pub const NR_SETREUID: i32 = 145;
pub const NR_SETUID: i32 = 146;
pub const NR_SETRESUID: i32 = 147;
pub const NR_GETRESUID: i32 = 148;
pub const NR_SETRESGID: i32 = 149;
pub const NR_GETRESGID: i32 = 150;
pub const NR_SETFSUID: i32 = 151;
pub const NR_SETFSGID: i32 = 152;
pub const NR_TIMES: i32 = 153;
pub const NR_SETPGID: i32 = 154;
pub const NR_GETPGID: i32 = 155;
pub const NR_GETSID: i32 = 156;
pub const NR_SETSID: i32 = 157;
pub const NR_GETGROUPS: i32 = 158;
pub const NR_SETGROUPS: i32 = 159;
pub const NR_UNAME: i32 = 160;
pub const NR_SETHOSTNAME: i32 = 161;
pub const NR_SETDOMAINNAME: i32 = 162;
pub const NR_GETRLIMIT: i32 = 163;
pub const NR_SETRLIMIT: i32 = 164;
pub const NR_GETRUSAGE: i32 = 165;
pub const NR_UMASK: i32 = 166;
pub const NR_PRCTL: i32 = 167;
pub const NR_GETCPU: i32 = 168;
pub const NR_GETTIMEOFDAY: i32 = 169;
pub const NR_SETTIMEOFDAY: i32 = 170;
pub const NR_ADJTIMEX: i32 = 171;
pub const NR_GETPID: i32 = 172;
pub const NR_GETPPID: i32 = 173;
pub const NR_GETUID: i32 = 174;
pub const NR_GETEUID: i32 = 175;
pub const NR_GETGID: i32 = 176;
pub const NR_GETEGID: i32 = 177;
pub const NR_GETTID: i32 = 178;
pub const NR_SYSINFO: i32 = 179;
pub const NR_MQ_OPEN: i32 = 180;
pub const NR_MQ_UNLINK: i32 = 181;
pub const NR_MQ_TIMEDSEND: i32 = 182;
pub const NR_MQ_TIMEDRECEIVE: i32 = 183;
pub const NR_MQ_NOTIFY: i32 = 184;
pub const NR_MQ_GETSETATTR: i32 = 185;
pub const NR_MSGGET: i32 = 186;
pub const NR_MSGCTL: i32 = 187;
pub const NR_MSGRCV: i32 = 188;
pub const NR_MSGSND: i32 = 189;
pub const NR_SEMGET: i32 = 190;
pub const NR_SEMCTL: i32 = 191;
pub const NR_SEMTIMEDOP: i32 = 192;
pub const NR_SEMOP: i32 = 193;
pub const NR_SHMGET: i32 = 194;
pub const NR_SHMCTL: i32 = 195;
pub const NR_SHMAT: i32 = 196;
pub const NR_SHMDT: i32 = 197;
pub const NR_SOCKET: i32 = 198;
pub const NR_SOCKETPAIR: i32 = 199;
pub const NR_BIND: i32 = 200;
pub const NR_LISTEN: i32 = 201;
pub const NR_ACCEPT: i32 = 202;
pub const NR_CONNECT: i32 = 203;
pub const NR_GETSOCKNAME: i32 = 204;
pub const NR_GETPEERNAME: i32 = 205;
pub const NR_SENDTO: i32 = 206;
pub const NR_RECVFROM: i32 = 207;
pub const NR_SETSOCKOPT: i32 = 208;
pub const NR_GETSOCKOPT: i32 = 209;
pub const NR_SHUTDOWN: i32 = 210;
pub const NR_SENDMSG: i32 = 211;
pub const NR_RECVMSG: i32 = 212;
pub const NR_READAHEAD: i32 = 213;
pub const NR_BRK: i32 = 214;
pub const NR_MUNMAP: i32 = 215;
pub const NR_MREMAP: i32 = 216;
pub const NR_ADD_KEY: i32 = 217;
pub const NR_REQUEST_KEY: i32 = 218;
pub const NR_KEYCTL: i32 = 219;
pub const NR_CLONE: i32 = 220;
pub const NR_EXECVE: i32 = 221;
pub const NR_MMAP: i32 = 222;
pub const NR_FADVISE64: i32 = 223;
pub const NR_SWAPON: i32 = 224;
pub const NR_SWAPOFF: i32 = 225;
pub const NR_MPROTECT: i32 = 226;
pub const NR_MSYNC: i32 = 227;
pub const NR_MLOCK: i32 = 228;
pub const NR_MUNLOCK: i32 = 229;
pub const NR_MLOCKALL: i32 = 230;
pub const NR_MUNLOCKALL: i32 = 231;
pub const NR_MINCORE: i32 = 232;
pub const NR_MADVISE: i32 = 233;
pub const NR_REMAP_FILE_PAGES: i32 = 234;
pub const NR_MBIND: i32 = 235;
pub const NR_GET_MEMPOLICY: i32 = 236;
pub const NR_SET_MEMPOLICY: i32 = 237;
pub const NR_MIGRATE_PAGES: i32 = 238;
pub const NR_MOVE_PAGES: i32 = 239;
pub const NR_RT_TGSIGQUEUEINFO: i32 = 240;
pub const NR_PERF_EVENT_OPEN: i32 = 241;
pub const NR_ACCEPT4: i32 = 242;
pub const NR_RECVMMSG: i32 = 243;
pub const NR_WAIT4: i32 = 260;
pub const NR_PRLIMIT64: i32 = 261;
pub const NR_FANOTIFY_INIT: i32 = 262;
pub const NR_FANOTIFY_MARK: i32 = 263;
pub const NR_NAME_TO_HANDLE_AT: i32 = 264;
pub const NR_OPEN_BY_HANDLE_AT: i32 = 265;
pub const NR_CLOCK_ADJTIME: i32 = 266;
pub const NR_SYNCFS: i32 = 267;
pub const NR_SETNS: i32 = 268;
pub const NR_SENDMMSG: i32 = 269;
pub const NR_PROCESS_VM_READV: i32 = 270;
pub const NR_PROCESS_VM_WRITEV: i32 = 271;
pub const NR_KCMP: i32 = 272;
pub const NR_FINIT_MODULE: i32 = 273;
pub const NR_SCHED_SETATTR: i32 = 274;
pub const NR_SCHED_GETATTR: i32 = 275;
pub const NR_RENAMEAT2: i32 = 276;
pub const NR_SECCOMP: i32 = 277;
pub const NR_GETRANDOM: i32 = 278;
pub const NR_MEMFD_CREATE: i32 = 279;
pub const NR_BPF: i32 = 280;
pub const NR_EXECVEAT: i32 = 281;
pub const NR_USERFAULTFD: i32 = 282;
pub const NR_MEMBARRIER: i32 = 283;
pub const NR_MLOCK2: i32 = 284;
pub const NR_COPY_FILE_RANGE: i32 = 285;
pub const NR_PREADV2: i32 = 286;
pub const NR_PWRITEV2: i32 = 287;
pub const NR_PKEY_MPROTECT: i32 = 288;
pub const NR_PKEY_ALLOC: i32 = 289;
pub const NR_PKEY_FREE: i32 = 290;
pub const NR_STATX: i32 = 291;
pub const NR_IO_PGETEVENTS: i32 = 292;
pub const NR_RSEQ: i32 = 293;
pub const NR_KEXEC_FILE_LOAD: i32 = 294;
pub const NR_PIDFD_SEND_SIGNAL: i32 = 424;
pub const NR_IO_URING_SETUP: i32 = 425;
pub const NR_IO_URING_ENTER: i32 = 426;
pub const NR_IO_URING_REGISTER: i32 = 427;
pub const NR_OPEN_TREE: i32 = 428;
pub const NR_MOVE_MOUNT: i32 = 429;
pub const NR_FSOPEN: i32 = 430;
pub const NR_FSCONFIG: i32 = 431;
pub const NR_FSMOUNT: i32 = 432;
pub const NR_FSPICK: i32 = 433;
pub const NR_PIDFD_OPEN: i32 = 434;
pub const NR_CLONE3: i32 = 435;
pub const NR_CLOSE_RANGE: i32 = 436;
pub const NR_OPENAT2: i32 = 437;
pub const NR_PIDFD_GETFD: i32 = 438;
pub const NR_FACCESSAT2: i32 = 439;
pub const NR_PROCESS_MADVISE: i32 = 440;
pub const NR_EPOLL_PWAIT2: i32 = 441;
pub const NR_MOUNT_SETATTR: i32 = 442;
pub const NR_QUOTACTL_PATH: i32 = 443;
pub const NR_LANDLOCK_CREATE_RULESET: i32 = 444;
pub const NR_LANDLOCK_ADD_RULE: i32 = 445;
pub const NR_LANDLOCK_RESTRICT_SELF: i32 = 446;
pub const NR_MEMFD_SECRET: i32 = 447;
pub const NR_PROCESS_MRELEASE: i32 = 448;
pub const NR_FUTEX_WAITV: i32 = 449;
pub const NR_SET_MEMPOLICY_HOME_NODE: i32 = 450;
pub const NR_CACHESTAT: i32 = 451;
pub const NR_FCHMODAT2: i32 = 452;
pub const NR_MAP_SHADOW_STACK: i32 = 453;
pub const NR_FUTEX_WAKE: i32 = 454;
pub const NR_FUTEX_WAIT: i32 = 455;
pub const NR_FUTEX_REQUEUE: i32 = 456;
pub const NR_STATMOUNT: i32 = 457;
pub const NR_LISTMOUNT: i32 = 458;
pub const NR_LSM_GET_SELF_ATTR: i32 = 459;
pub const NR_LSM_SET_SELF_ATTR: i32 = 460;
pub const NR_LSM_LIST_MODULES: i32 = 461;
pub const NR_MSEAL: i32 = 462;

/// Every constant of this module, with its C++ name, in the order of the C++ file.
pub const ALL: &[(&str, i32)] = &[
    ("__NR_io_setup", NR_IO_SETUP),
    ("__NR_io_destroy", NR_IO_DESTROY),
    ("__NR_io_submit", NR_IO_SUBMIT),
    ("__NR_io_cancel", NR_IO_CANCEL),
    ("__NR_io_getevents", NR_IO_GETEVENTS),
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
    ("__NR_getcwd", NR_GETCWD),
    ("__NR_lookup_dcookie", NR_LOOKUP_DCOOKIE),
    ("__NR_eventfd2", NR_EVENTFD2),
    ("__NR_epoll_create1", NR_EPOLL_CREATE1),
    ("__NR_epoll_ctl", NR_EPOLL_CTL),
    ("__NR_epoll_pwait", NR_EPOLL_PWAIT),
    ("__NR_dup", NR_DUP),
    ("__NR_dup3", NR_DUP3),
    ("__NR_fcntl", NR_FCNTL),
    ("__NR_inotify_init1", NR_INOTIFY_INIT1),
    ("__NR_inotify_add_watch", NR_INOTIFY_ADD_WATCH),
    ("__NR_inotify_rm_watch", NR_INOTIFY_RM_WATCH),
    ("__NR_ioctl", NR_IOCTL),
    ("__NR_ioprio_set", NR_IOPRIO_SET),
    ("__NR_ioprio_get", NR_IOPRIO_GET),
    ("__NR_flock", NR_FLOCK),
    ("__NR_mknodat", NR_MKNODAT),
    ("__NR_mkdirat", NR_MKDIRAT),
    ("__NR_unlinkat", NR_UNLINKAT),
    ("__NR_symlinkat", NR_SYMLINKAT),
    ("__NR_linkat", NR_LINKAT),
    ("__NR_renameat", NR_RENAMEAT),
    ("__NR_umount2", NR_UMOUNT2),
    ("__NR_mount", NR_MOUNT),
    ("__NR_pivot_root", NR_PIVOT_ROOT),
    ("__NR_nfsservctl", NR_NFSSERVCTL),
    ("__NR_statfs", NR_STATFS),
    ("__NR_fstatfs", NR_FSTATFS),
    ("__NR_truncate", NR_TRUNCATE),
    ("__NR_ftruncate", NR_FTRUNCATE),
    ("__NR_fallocate", NR_FALLOCATE),
    ("__NR_faccessat", NR_FACCESSAT),
    ("__NR_chdir", NR_CHDIR),
    ("__NR_fchdir", NR_FCHDIR),
    ("__NR_chroot", NR_CHROOT),
    ("__NR_fchmod", NR_FCHMOD),
    ("__NR_fchmodat", NR_FCHMODAT),
    ("__NR_fchownat", NR_FCHOWNAT),
    ("__NR_fchown", NR_FCHOWN),
    ("__NR_openat", NR_OPENAT),
    ("__NR_close", NR_CLOSE),
    ("__NR_vhangup", NR_VHANGUP),
    ("__NR_pipe2", NR_PIPE2),
    ("__NR_quotactl", NR_QUOTACTL),
    ("__NR_getdents64", NR_GETDENTS64),
    ("__NR_lseek", NR_LSEEK),
    ("__NR_read", NR_READ),
    ("__NR_write", NR_WRITE),
    ("__NR_readv", NR_READV),
    ("__NR_writev", NR_WRITEV),
    ("__NR_pread64", NR_PREAD64),
    ("__NR_pwrite64", NR_PWRITE64),
    ("__NR_preadv", NR_PREADV),
    ("__NR_pwritev", NR_PWRITEV),
    ("__NR_sendfile", NR_SENDFILE),
    ("__NR_pselect6", NR_PSELECT6),
    ("__NR_ppoll", NR_PPOLL),
    ("__NR_signalfd4", NR_SIGNALFD4),
    ("__NR_vmsplice", NR_VMSPLICE),
    ("__NR_splice", NR_SPLICE),
    ("__NR_tee", NR_TEE),
    ("__NR_readlinkat", NR_READLINKAT),
    ("__NR_newfstatat", NR_NEWFSTATAT),
    ("__NR_fstat", NR_FSTAT),
    ("__NR_sync", NR_SYNC),
    ("__NR_fsync", NR_FSYNC),
    ("__NR_fdatasync", NR_FDATASYNC),
    ("__NR_sync_file_range", NR_SYNC_FILE_RANGE),
    ("__NR_timerfd_create", NR_TIMERFD_CREATE),
    ("__NR_timerfd_settime", NR_TIMERFD_SETTIME),
    ("__NR_timerfd_gettime", NR_TIMERFD_GETTIME),
    ("__NR_utimensat", NR_UTIMENSAT),
    ("__NR_acct", NR_ACCT),
    ("__NR_capget", NR_CAPGET),
    ("__NR_capset", NR_CAPSET),
    ("__NR_personality", NR_PERSONALITY),
    ("__NR_exit", NR_EXIT),
    ("__NR_exit_group", NR_EXIT_GROUP),
    ("__NR_waitid", NR_WAITID),
    ("__NR_set_tid_address", NR_SET_TID_ADDRESS),
    ("__NR_unshare", NR_UNSHARE),
    ("__NR_futex", NR_FUTEX),
    ("__NR_set_robust_list", NR_SET_ROBUST_LIST),
    ("__NR_get_robust_list", NR_GET_ROBUST_LIST),
    ("__NR_nanosleep", NR_NANOSLEEP),
    ("__NR_getitimer", NR_GETITIMER),
    ("__NR_setitimer", NR_SETITIMER),
    ("__NR_kexec_load", NR_KEXEC_LOAD),
    ("__NR_init_module", NR_INIT_MODULE),
    ("__NR_delete_module", NR_DELETE_MODULE),
    ("__NR_timer_create", NR_TIMER_CREATE),
    ("__NR_timer_gettime", NR_TIMER_GETTIME),
    ("__NR_timer_getoverrun", NR_TIMER_GETOVERRUN),
    ("__NR_timer_settime", NR_TIMER_SETTIME),
    ("__NR_timer_delete", NR_TIMER_DELETE),
    ("__NR_clock_settime", NR_CLOCK_SETTIME),
    ("__NR_clock_gettime", NR_CLOCK_GETTIME),
    ("__NR_clock_getres", NR_CLOCK_GETRES),
    ("__NR_clock_nanosleep", NR_CLOCK_NANOSLEEP),
    ("__NR_syslog", NR_SYSLOG),
    ("__NR_ptrace", NR_PTRACE),
    ("__NR_sched_setparam", NR_SCHED_SETPARAM),
    ("__NR_sched_setscheduler", NR_SCHED_SETSCHEDULER),
    ("__NR_sched_getscheduler", NR_SCHED_GETSCHEDULER),
    ("__NR_sched_getparam", NR_SCHED_GETPARAM),
    ("__NR_sched_setaffinity", NR_SCHED_SETAFFINITY),
    ("__NR_sched_getaffinity", NR_SCHED_GETAFFINITY),
    ("__NR_sched_yield", NR_SCHED_YIELD),
    ("__NR_sched_get_priority_max", NR_SCHED_GET_PRIORITY_MAX),
    ("__NR_sched_get_priority_min", NR_SCHED_GET_PRIORITY_MIN),
    ("__NR_sched_rr_get_interval", NR_SCHED_RR_GET_INTERVAL),
    ("__NR_restart_syscall", NR_RESTART_SYSCALL),
    ("__NR_kill", NR_KILL),
    ("__NR_tkill", NR_TKILL),
    ("__NR_tgkill", NR_TGKILL),
    ("__NR_sigaltstack", NR_SIGALTSTACK),
    ("__NR_rt_sigsuspend", NR_RT_SIGSUSPEND),
    ("__NR_rt_sigaction", NR_RT_SIGACTION),
    ("__NR_rt_sigprocmask", NR_RT_SIGPROCMASK),
    ("__NR_rt_sigpending", NR_RT_SIGPENDING),
    ("__NR_rt_sigtimedwait", NR_RT_SIGTIMEDWAIT),
    ("__NR_rt_sigqueueinfo", NR_RT_SIGQUEUEINFO),
    ("__NR_rt_sigreturn", NR_RT_SIGRETURN),
    ("__NR_setpriority", NR_SETPRIORITY),
    ("__NR_getpriority", NR_GETPRIORITY),
    ("__NR_reboot", NR_REBOOT),
    ("__NR_setregid", NR_SETREGID),
    ("__NR_setgid", NR_SETGID),
    ("__NR_setreuid", NR_SETREUID),
    ("__NR_setuid", NR_SETUID),
    ("__NR_setresuid", NR_SETRESUID),
    ("__NR_getresuid", NR_GETRESUID),
    ("__NR_setresgid", NR_SETRESGID),
    ("__NR_getresgid", NR_GETRESGID),
    ("__NR_setfsuid", NR_SETFSUID),
    ("__NR_setfsgid", NR_SETFSGID),
    ("__NR_times", NR_TIMES),
    ("__NR_setpgid", NR_SETPGID),
    ("__NR_getpgid", NR_GETPGID),
    ("__NR_getsid", NR_GETSID),
    ("__NR_setsid", NR_SETSID),
    ("__NR_getgroups", NR_GETGROUPS),
    ("__NR_setgroups", NR_SETGROUPS),
    ("__NR_uname", NR_UNAME),
    ("__NR_sethostname", NR_SETHOSTNAME),
    ("__NR_setdomainname", NR_SETDOMAINNAME),
    ("__NR_getrlimit", NR_GETRLIMIT),
    ("__NR_setrlimit", NR_SETRLIMIT),
    ("__NR_getrusage", NR_GETRUSAGE),
    ("__NR_umask", NR_UMASK),
    ("__NR_prctl", NR_PRCTL),
    ("__NR_getcpu", NR_GETCPU),
    ("__NR_gettimeofday", NR_GETTIMEOFDAY),
    ("__NR_settimeofday", NR_SETTIMEOFDAY),
    ("__NR_adjtimex", NR_ADJTIMEX),
    ("__NR_getpid", NR_GETPID),
    ("__NR_getppid", NR_GETPPID),
    ("__NR_getuid", NR_GETUID),
    ("__NR_geteuid", NR_GETEUID),
    ("__NR_getgid", NR_GETGID),
    ("__NR_getegid", NR_GETEGID),
    ("__NR_gettid", NR_GETTID),
    ("__NR_sysinfo", NR_SYSINFO),
    ("__NR_mq_open", NR_MQ_OPEN),
    ("__NR_mq_unlink", NR_MQ_UNLINK),
    ("__NR_mq_timedsend", NR_MQ_TIMEDSEND),
    ("__NR_mq_timedreceive", NR_MQ_TIMEDRECEIVE),
    ("__NR_mq_notify", NR_MQ_NOTIFY),
    ("__NR_mq_getsetattr", NR_MQ_GETSETATTR),
    ("__NR_msgget", NR_MSGGET),
    ("__NR_msgctl", NR_MSGCTL),
    ("__NR_msgrcv", NR_MSGRCV),
    ("__NR_msgsnd", NR_MSGSND),
    ("__NR_semget", NR_SEMGET),
    ("__NR_semctl", NR_SEMCTL),
    ("__NR_semtimedop", NR_SEMTIMEDOP),
    ("__NR_semop", NR_SEMOP),
    ("__NR_shmget", NR_SHMGET),
    ("__NR_shmctl", NR_SHMCTL),
    ("__NR_shmat", NR_SHMAT),
    ("__NR_shmdt", NR_SHMDT),
    ("__NR_socket", NR_SOCKET),
    ("__NR_socketpair", NR_SOCKETPAIR),
    ("__NR_bind", NR_BIND),
    ("__NR_listen", NR_LISTEN),
    ("__NR_accept", NR_ACCEPT),
    ("__NR_connect", NR_CONNECT),
    ("__NR_getsockname", NR_GETSOCKNAME),
    ("__NR_getpeername", NR_GETPEERNAME),
    ("__NR_sendto", NR_SENDTO),
    ("__NR_recvfrom", NR_RECVFROM),
    ("__NR_setsockopt", NR_SETSOCKOPT),
    ("__NR_getsockopt", NR_GETSOCKOPT),
    ("__NR_shutdown", NR_SHUTDOWN),
    ("__NR_sendmsg", NR_SENDMSG),
    ("__NR_recvmsg", NR_RECVMSG),
    ("__NR_readahead", NR_READAHEAD),
    ("__NR_brk", NR_BRK),
    ("__NR_munmap", NR_MUNMAP),
    ("__NR_mremap", NR_MREMAP),
    ("__NR_add_key", NR_ADD_KEY),
    ("__NR_request_key", NR_REQUEST_KEY),
    ("__NR_keyctl", NR_KEYCTL),
    ("__NR_clone", NR_CLONE),
    ("__NR_execve", NR_EXECVE),
    ("__NR_mmap", NR_MMAP),
    ("__NR_fadvise64", NR_FADVISE64),
    ("__NR_swapon", NR_SWAPON),
    ("__NR_swapoff", NR_SWAPOFF),
    ("__NR_mprotect", NR_MPROTECT),
    ("__NR_msync", NR_MSYNC),
    ("__NR_mlock", NR_MLOCK),
    ("__NR_munlock", NR_MUNLOCK),
    ("__NR_mlockall", NR_MLOCKALL),
    ("__NR_munlockall", NR_MUNLOCKALL),
    ("__NR_mincore", NR_MINCORE),
    ("__NR_madvise", NR_MADVISE),
    ("__NR_remap_file_pages", NR_REMAP_FILE_PAGES),
    ("__NR_mbind", NR_MBIND),
    ("__NR_get_mempolicy", NR_GET_MEMPOLICY),
    ("__NR_set_mempolicy", NR_SET_MEMPOLICY),
    ("__NR_migrate_pages", NR_MIGRATE_PAGES),
    ("__NR_move_pages", NR_MOVE_PAGES),
    ("__NR_rt_tgsigqueueinfo", NR_RT_TGSIGQUEUEINFO),
    ("__NR_perf_event_open", NR_PERF_EVENT_OPEN),
    ("__NR_accept4", NR_ACCEPT4),
    ("__NR_recvmmsg", NR_RECVMMSG),
    ("__NR_wait4", NR_WAIT4),
    ("__NR_prlimit64", NR_PRLIMIT64),
    ("__NR_fanotify_init", NR_FANOTIFY_INIT),
    ("__NR_fanotify_mark", NR_FANOTIFY_MARK),
    ("__NR_name_to_handle_at", NR_NAME_TO_HANDLE_AT),
    ("__NR_open_by_handle_at", NR_OPEN_BY_HANDLE_AT),
    ("__NR_clock_adjtime", NR_CLOCK_ADJTIME),
    ("__NR_syncfs", NR_SYNCFS),
    ("__NR_setns", NR_SETNS),
    ("__NR_sendmmsg", NR_SENDMMSG),
    ("__NR_process_vm_readv", NR_PROCESS_VM_READV),
    ("__NR_process_vm_writev", NR_PROCESS_VM_WRITEV),
    ("__NR_kcmp", NR_KCMP),
    ("__NR_finit_module", NR_FINIT_MODULE),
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
    ("__NR_io_pgetevents", NR_IO_PGETEVENTS),
    ("__NR_rseq", NR_RSEQ),
    ("__NR_kexec_file_load", NR_KEXEC_FILE_LOAD),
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
    ("__NR_quotactl_path", NR_QUOTACTL_PATH),
    ("__NR_landlock_create_ruleset", NR_LANDLOCK_CREATE_RULESET),
    ("__NR_landlock_add_rule", NR_LANDLOCK_ADD_RULE),
    ("__NR_landlock_restrict_self", NR_LANDLOCK_RESTRICT_SELF),
    ("__NR_memfd_secret", NR_MEMFD_SECRET),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_match_the_cpp_header() {
        assert_eq!(ALL.len(), 318);
        assert_eq!(ALL[0], ("__NR_io_setup", 0));
        assert_eq!(ALL[159], ("__NR_setgroups", 159));
        assert_eq!(ALL[317], ("__NR_mseal", 462));
        assert_eq!(NR_IO_SETUP, 0);
        assert_eq!(NR_MSEAL, 462);
    }

    #[test]
    fn values_are_unique() {
        let mut values: Vec<i32> = ALL.iter().map(|&(_, value)| value).collect();
        values.sort_unstable();
        assert_eq!(values.len(), ALL.len());
    }
}
