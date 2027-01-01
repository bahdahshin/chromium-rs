// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Linux system call numbers for x86-64, from
//! sandbox/linux/system_headers/x86_64_linux_syscalls.h.
/// `__NR_read`.
pub const NR_READ: u32 = 0;
/// `__NR_write`.
pub const NR_WRITE: u32 = 1;
/// `__NR_open`.
pub const NR_OPEN: u32 = 2;
/// `__NR_close`.
pub const NR_CLOSE: u32 = 3;
/// `__NR_stat`.
pub const NR_STAT: u32 = 4;
/// `__NR_fstat`.
pub const NR_FSTAT: u32 = 5;
/// `__NR_lstat`.
pub const NR_LSTAT: u32 = 6;
/// `__NR_poll`.
pub const NR_POLL: u32 = 7;
/// `__NR_lseek`.
pub const NR_LSEEK: u32 = 8;
/// `__NR_mmap`.
pub const NR_MMAP: u32 = 9;
/// `__NR_mprotect`.
pub const NR_MPROTECT: u32 = 10;
/// `__NR_munmap`.
pub const NR_MUNMAP: u32 = 11;
/// `__NR_brk`.
pub const NR_BRK: u32 = 12;
/// `__NR_rt_sigaction`.
pub const NR_RT_SIGACTION: u32 = 13;
/// `__NR_rt_sigprocmask`.
pub const NR_RT_SIGPROCMASK: u32 = 14;
/// `__NR_rt_sigreturn`.
pub const NR_RT_SIGRETURN: u32 = 15;
/// `__NR_ioctl`.
pub const NR_IOCTL: u32 = 16;
/// `__NR_pread64`.
pub const NR_PREAD64: u32 = 17;
/// `__NR_pwrite64`.
pub const NR_PWRITE64: u32 = 18;
/// `__NR_readv`.
pub const NR_READV: u32 = 19;
/// `__NR_writev`.
pub const NR_WRITEV: u32 = 20;
/// `__NR_access`.
pub const NR_ACCESS: u32 = 21;
/// `__NR_pipe`.
pub const NR_PIPE: u32 = 22;
/// `__NR_select`.
pub const NR_SELECT: u32 = 23;
/// `__NR_sched_yield`.
pub const NR_SCHED_YIELD: u32 = 24;
/// `__NR_mremap`.
pub const NR_MREMAP: u32 = 25;
/// `__NR_msync`.
pub const NR_MSYNC: u32 = 26;
/// `__NR_mincore`.
pub const NR_MINCORE: u32 = 27;
/// `__NR_madvise`.
pub const NR_MADVISE: u32 = 28;
/// `__NR_shmget`.
pub const NR_SHMGET: u32 = 29;
/// `__NR_shmat`.
pub const NR_SHMAT: u32 = 30;
/// `__NR_shmctl`.
pub const NR_SHMCTL: u32 = 31;
/// `__NR_dup`.
pub const NR_DUP: u32 = 32;
/// `__NR_dup2`.
pub const NR_DUP2: u32 = 33;
/// `__NR_pause`.
pub const NR_PAUSE: u32 = 34;
/// `__NR_nanosleep`.
pub const NR_NANOSLEEP: u32 = 35;
/// `__NR_getitimer`.
pub const NR_GETITIMER: u32 = 36;
/// `__NR_alarm`.
pub const NR_ALARM: u32 = 37;
/// `__NR_setitimer`.
pub const NR_SETITIMER: u32 = 38;
/// `__NR_getpid`.
pub const NR_GETPID: u32 = 39;
/// `__NR_sendfile`.
pub const NR_SENDFILE: u32 = 40;
/// `__NR_socket`.
pub const NR_SOCKET: u32 = 41;
/// `__NR_connect`.
pub const NR_CONNECT: u32 = 42;
/// `__NR_accept`.
pub const NR_ACCEPT: u32 = 43;
/// `__NR_sendto`.
pub const NR_SENDTO: u32 = 44;
/// `__NR_recvfrom`.
pub const NR_RECVFROM: u32 = 45;
/// `__NR_sendmsg`.
pub const NR_SENDMSG: u32 = 46;
/// `__NR_recvmsg`.
pub const NR_RECVMSG: u32 = 47;
/// `__NR_shutdown`.
pub const NR_SHUTDOWN: u32 = 48;
/// `__NR_bind`.
pub const NR_BIND: u32 = 49;
/// `__NR_listen`.
pub const NR_LISTEN: u32 = 50;
/// `__NR_getsockname`.
pub const NR_GETSOCKNAME: u32 = 51;
/// `__NR_getpeername`.
pub const NR_GETPEERNAME: u32 = 52;
/// `__NR_socketpair`.
pub const NR_SOCKETPAIR: u32 = 53;
/// `__NR_setsockopt`.
pub const NR_SETSOCKOPT: u32 = 54;
/// `__NR_getsockopt`.
pub const NR_GETSOCKOPT: u32 = 55;
/// `__NR_clone`.
pub const NR_CLONE: u32 = 56;
/// `__NR_fork`.
pub const NR_FORK: u32 = 57;
/// `__NR_vfork`.
pub const NR_VFORK: u32 = 58;
/// `__NR_execve`.
pub const NR_EXECVE: u32 = 59;
/// `__NR_exit`.
pub const NR_EXIT: u32 = 60;
/// `__NR_wait4`.
pub const NR_WAIT4: u32 = 61;
/// `__NR_kill`.
pub const NR_KILL: u32 = 62;
/// `__NR_uname`.
pub const NR_UNAME: u32 = 63;
/// `__NR_semget`.
pub const NR_SEMGET: u32 = 64;
/// `__NR_semop`.
pub const NR_SEMOP: u32 = 65;
/// `__NR_semctl`.
pub const NR_SEMCTL: u32 = 66;
/// `__NR_shmdt`.
pub const NR_SHMDT: u32 = 67;
/// `__NR_msgget`.
pub const NR_MSGGET: u32 = 68;
/// `__NR_msgsnd`.
pub const NR_MSGSND: u32 = 69;
/// `__NR_msgrcv`.
pub const NR_MSGRCV: u32 = 70;
/// `__NR_msgctl`.
pub const NR_MSGCTL: u32 = 71;
/// `__NR_fcntl`.
pub const NR_FCNTL: u32 = 72;
/// `__NR_flock`.
pub const NR_FLOCK: u32 = 73;
/// `__NR_fsync`.
pub const NR_FSYNC: u32 = 74;
/// `__NR_fdatasync`.
pub const NR_FDATASYNC: u32 = 75;
/// `__NR_truncate`.
pub const NR_TRUNCATE: u32 = 76;
/// `__NR_ftruncate`.
pub const NR_FTRUNCATE: u32 = 77;
/// `__NR_getdents`.
pub const NR_GETDENTS: u32 = 78;
/// `__NR_getcwd`.
pub const NR_GETCWD: u32 = 79;
/// `__NR_chdir`.
pub const NR_CHDIR: u32 = 80;
/// `__NR_fchdir`.
pub const NR_FCHDIR: u32 = 81;
/// `__NR_rename`.
pub const NR_RENAME: u32 = 82;
/// `__NR_mkdir`.
pub const NR_MKDIR: u32 = 83;
/// `__NR_rmdir`.
pub const NR_RMDIR: u32 = 84;
/// `__NR_creat`.
pub const NR_CREAT: u32 = 85;
/// `__NR_link`.
pub const NR_LINK: u32 = 86;
/// `__NR_unlink`.
pub const NR_UNLINK: u32 = 87;
/// `__NR_symlink`.
pub const NR_SYMLINK: u32 = 88;
/// `__NR_readlink`.
pub const NR_READLINK: u32 = 89;
/// `__NR_chmod`.
pub const NR_CHMOD: u32 = 90;
/// `__NR_fchmod`.
pub const NR_FCHMOD: u32 = 91;
/// `__NR_chown`.
pub const NR_CHOWN: u32 = 92;
/// `__NR_fchown`.
pub const NR_FCHOWN: u32 = 93;
/// `__NR_lchown`.
pub const NR_LCHOWN: u32 = 94;
/// `__NR_umask`.
pub const NR_UMASK: u32 = 95;
/// `__NR_gettimeofday`.
pub const NR_GETTIMEOFDAY: u32 = 96;
/// `__NR_getrlimit`.
pub const NR_GETRLIMIT: u32 = 97;
/// `__NR_getrusage`.
pub const NR_GETRUSAGE: u32 = 98;
/// `__NR_sysinfo`.
pub const NR_SYSINFO: u32 = 99;
/// `__NR_times`.
pub const NR_TIMES: u32 = 100;
/// `__NR_ptrace`.
pub const NR_PTRACE: u32 = 101;
/// `__NR_getuid`.
pub const NR_GETUID: u32 = 102;
/// `__NR_syslog`.
pub const NR_SYSLOG: u32 = 103;
/// `__NR_getgid`.
pub const NR_GETGID: u32 = 104;
/// `__NR_setuid`.
pub const NR_SETUID: u32 = 105;
/// `__NR_setgid`.
pub const NR_SETGID: u32 = 106;
/// `__NR_geteuid`.
pub const NR_GETEUID: u32 = 107;
/// `__NR_getegid`.
pub const NR_GETEGID: u32 = 108;
/// `__NR_setpgid`.
pub const NR_SETPGID: u32 = 109;
/// `__NR_getppid`.
pub const NR_GETPPID: u32 = 110;
/// `__NR_getpgrp`.
pub const NR_GETPGRP: u32 = 111;
/// `__NR_setsid`.
pub const NR_SETSID: u32 = 112;
/// `__NR_setreuid`.
pub const NR_SETREUID: u32 = 113;
/// `__NR_setregid`.
pub const NR_SETREGID: u32 = 114;
/// `__NR_getgroups`.
pub const NR_GETGROUPS: u32 = 115;
/// `__NR_setgroups`.
pub const NR_SETGROUPS: u32 = 116;
/// `__NR_setresuid`.
pub const NR_SETRESUID: u32 = 117;
/// `__NR_getresuid`.
pub const NR_GETRESUID: u32 = 118;
/// `__NR_setresgid`.
pub const NR_SETRESGID: u32 = 119;
/// `__NR_getresgid`.
pub const NR_GETRESGID: u32 = 120;
/// `__NR_getpgid`.
pub const NR_GETPGID: u32 = 121;
/// `__NR_setfsuid`.
pub const NR_SETFSUID: u32 = 122;
/// `__NR_setfsgid`.
pub const NR_SETFSGID: u32 = 123;
/// `__NR_getsid`.
pub const NR_GETSID: u32 = 124;
/// `__NR_capget`.
pub const NR_CAPGET: u32 = 125;
/// `__NR_capset`.
pub const NR_CAPSET: u32 = 126;
/// `__NR_rt_sigpending`.
pub const NR_RT_SIGPENDING: u32 = 127;
/// `__NR_rt_sigtimedwait`.
pub const NR_RT_SIGTIMEDWAIT: u32 = 128;
/// `__NR_rt_sigqueueinfo`.
pub const NR_RT_SIGQUEUEINFO: u32 = 129;
/// `__NR_rt_sigsuspend`.
pub const NR_RT_SIGSUSPEND: u32 = 130;
/// `__NR_sigaltstack`.
pub const NR_SIGALTSTACK: u32 = 131;
/// `__NR_utime`.
pub const NR_UTIME: u32 = 132;
/// `__NR_mknod`.
pub const NR_MKNOD: u32 = 133;
/// `__NR_uselib`.
pub const NR_USELIB: u32 = 134;
/// `__NR_personality`.
pub const NR_PERSONALITY: u32 = 135;
/// `__NR_ustat`.
pub const NR_USTAT: u32 = 136;
/// `__NR_statfs`.
pub const NR_STATFS: u32 = 137;
/// `__NR_fstatfs`.
pub const NR_FSTATFS: u32 = 138;
/// `__NR_sysfs`.
pub const NR_SYSFS: u32 = 139;
/// `__NR_getpriority`.
pub const NR_GETPRIORITY: u32 = 140;
/// `__NR_setpriority`.
pub const NR_SETPRIORITY: u32 = 141;
/// `__NR_sched_setparam`.
pub const NR_SCHED_SETPARAM: u32 = 142;
/// `__NR_sched_getparam`.
pub const NR_SCHED_GETPARAM: u32 = 143;
/// `__NR_sched_setscheduler`.
pub const NR_SCHED_SETSCHEDULER: u32 = 144;
/// `__NR_sched_getscheduler`.
pub const NR_SCHED_GETSCHEDULER: u32 = 145;
/// `__NR_sched_get_priority_max`.
pub const NR_SCHED_GET_PRIORITY_MAX: u32 = 146;
/// `__NR_sched_get_priority_min`.
pub const NR_SCHED_GET_PRIORITY_MIN: u32 = 147;
/// `__NR_sched_rr_get_interval`.
pub const NR_SCHED_RR_GET_INTERVAL: u32 = 148;
/// `__NR_mlock`.
pub const NR_MLOCK: u32 = 149;
/// `__NR_munlock`.
pub const NR_MUNLOCK: u32 = 150;
/// `__NR_mlockall`.
pub const NR_MLOCKALL: u32 = 151;
/// `__NR_munlockall`.
pub const NR_MUNLOCKALL: u32 = 152;
/// `__NR_vhangup`.
pub const NR_VHANGUP: u32 = 153;
/// `__NR_modify_ldt`.
pub const NR_MODIFY_LDT: u32 = 154;
/// `__NR_pivot_root`.
pub const NR_PIVOT_ROOT: u32 = 155;
/// `__NR__sysctl`.
pub const NR__SYSCTL: u32 = 156;
/// `__NR_prctl`.
pub const NR_PRCTL: u32 = 157;
/// `__NR_arch_prctl`.
pub const NR_ARCH_PRCTL: u32 = 158;
/// `__NR_adjtimex`.
pub const NR_ADJTIMEX: u32 = 159;
/// `__NR_setrlimit`.
pub const NR_SETRLIMIT: u32 = 160;
/// `__NR_chroot`.
pub const NR_CHROOT: u32 = 161;
/// `__NR_sync`.
pub const NR_SYNC: u32 = 162;
/// `__NR_acct`.
pub const NR_ACCT: u32 = 163;
/// `__NR_settimeofday`.
pub const NR_SETTIMEOFDAY: u32 = 164;
/// `__NR_mount`.
pub const NR_MOUNT: u32 = 165;
/// `__NR_umount2`.
pub const NR_UMOUNT2: u32 = 166;
/// `__NR_swapon`.
pub const NR_SWAPON: u32 = 167;
/// `__NR_swapoff`.
pub const NR_SWAPOFF: u32 = 168;
/// `__NR_reboot`.
pub const NR_REBOOT: u32 = 169;
/// `__NR_sethostname`.
pub const NR_SETHOSTNAME: u32 = 170;
/// `__NR_setdomainname`.
pub const NR_SETDOMAINNAME: u32 = 171;
/// `__NR_iopl`.
pub const NR_IOPL: u32 = 172;
/// `__NR_ioperm`.
pub const NR_IOPERM: u32 = 173;
/// `__NR_create_module`.
pub const NR_CREATE_MODULE: u32 = 174;
/// `__NR_init_module`.
pub const NR_INIT_MODULE: u32 = 175;
/// `__NR_delete_module`.
pub const NR_DELETE_MODULE: u32 = 176;
/// `__NR_get_kernel_syms`.
pub const NR_GET_KERNEL_SYMS: u32 = 177;
/// `__NR_query_module`.
pub const NR_QUERY_MODULE: u32 = 178;
/// `__NR_quotactl`.
pub const NR_QUOTACTL: u32 = 179;
/// `__NR_nfsservctl`.
pub const NR_NFSSERVCTL: u32 = 180;
/// `__NR_getpmsg`.
pub const NR_GETPMSG: u32 = 181;
/// `__NR_putpmsg`.
pub const NR_PUTPMSG: u32 = 182;
/// `__NR_afs_syscall`.
pub const NR_AFS_SYSCALL: u32 = 183;
/// `__NR_tuxcall`.
pub const NR_TUXCALL: u32 = 184;
/// `__NR_security`.
pub const NR_SECURITY: u32 = 185;
/// `__NR_gettid`.
pub const NR_GETTID: u32 = 186;
/// `__NR_readahead`.
pub const NR_READAHEAD: u32 = 187;
/// `__NR_setxattr`.
pub const NR_SETXATTR: u32 = 188;
/// `__NR_lsetxattr`.
pub const NR_LSETXATTR: u32 = 189;
/// `__NR_fsetxattr`.
pub const NR_FSETXATTR: u32 = 190;
/// `__NR_getxattr`.
pub const NR_GETXATTR: u32 = 191;
/// `__NR_lgetxattr`.
pub const NR_LGETXATTR: u32 = 192;
/// `__NR_fgetxattr`.
pub const NR_FGETXATTR: u32 = 193;
/// `__NR_listxattr`.
pub const NR_LISTXATTR: u32 = 194;
/// `__NR_llistxattr`.
pub const NR_LLISTXATTR: u32 = 195;
/// `__NR_flistxattr`.
pub const NR_FLISTXATTR: u32 = 196;
/// `__NR_removexattr`.
pub const NR_REMOVEXATTR: u32 = 197;
/// `__NR_lremovexattr`.
pub const NR_LREMOVEXATTR: u32 = 198;
/// `__NR_fremovexattr`.
pub const NR_FREMOVEXATTR: u32 = 199;
/// `__NR_tkill`.
pub const NR_TKILL: u32 = 200;
/// `__NR_time`.
pub const NR_TIME: u32 = 201;
/// `__NR_futex`.
pub const NR_FUTEX: u32 = 202;
/// `__NR_sched_setaffinity`.
pub const NR_SCHED_SETAFFINITY: u32 = 203;
/// `__NR_sched_getaffinity`.
pub const NR_SCHED_GETAFFINITY: u32 = 204;
/// `__NR_set_thread_area`.
pub const NR_SET_THREAD_AREA: u32 = 205;
/// `__NR_io_setup`.
pub const NR_IO_SETUP: u32 = 206;
/// `__NR_io_destroy`.
pub const NR_IO_DESTROY: u32 = 207;
/// `__NR_io_getevents`.
pub const NR_IO_GETEVENTS: u32 = 208;
/// `__NR_io_submit`.
pub const NR_IO_SUBMIT: u32 = 209;
/// `__NR_io_cancel`.
pub const NR_IO_CANCEL: u32 = 210;
/// `__NR_get_thread_area`.
pub const NR_GET_THREAD_AREA: u32 = 211;
/// `__NR_lookup_dcookie`.
pub const NR_LOOKUP_DCOOKIE: u32 = 212;
/// `__NR_epoll_create`.
pub const NR_EPOLL_CREATE: u32 = 213;
/// `__NR_epoll_ctl_old`.
pub const NR_EPOLL_CTL_OLD: u32 = 214;
/// `__NR_epoll_wait_old`.
pub const NR_EPOLL_WAIT_OLD: u32 = 215;
/// `__NR_remap_file_pages`.
pub const NR_REMAP_FILE_PAGES: u32 = 216;
/// `__NR_getdents64`.
pub const NR_GETDENTS64: u32 = 217;
/// `__NR_set_tid_address`.
pub const NR_SET_TID_ADDRESS: u32 = 218;
/// `__NR_restart_syscall`.
pub const NR_RESTART_SYSCALL: u32 = 219;
/// `__NR_semtimedop`.
pub const NR_SEMTIMEDOP: u32 = 220;
/// `__NR_fadvise64`.
pub const NR_FADVISE64: u32 = 221;
/// `__NR_timer_create`.
pub const NR_TIMER_CREATE: u32 = 222;
/// `__NR_timer_settime`.
pub const NR_TIMER_SETTIME: u32 = 223;
/// `__NR_timer_gettime`.
pub const NR_TIMER_GETTIME: u32 = 224;
/// `__NR_timer_getoverrun`.
pub const NR_TIMER_GETOVERRUN: u32 = 225;
/// `__NR_timer_delete`.
pub const NR_TIMER_DELETE: u32 = 226;
/// `__NR_clock_settime`.
pub const NR_CLOCK_SETTIME: u32 = 227;
/// `__NR_clock_gettime`.
pub const NR_CLOCK_GETTIME: u32 = 228;
/// `__NR_clock_getres`.
pub const NR_CLOCK_GETRES: u32 = 229;
/// `__NR_clock_nanosleep`.
pub const NR_CLOCK_NANOSLEEP: u32 = 230;
/// `__NR_exit_group`.
pub const NR_EXIT_GROUP: u32 = 231;
/// `__NR_epoll_wait`.
pub const NR_EPOLL_WAIT: u32 = 232;
/// `__NR_epoll_ctl`.
pub const NR_EPOLL_CTL: u32 = 233;
/// `__NR_tgkill`.
pub const NR_TGKILL: u32 = 234;
/// `__NR_utimes`.
pub const NR_UTIMES: u32 = 235;
/// `__NR_vserver`.
pub const NR_VSERVER: u32 = 236;
/// `__NR_mbind`.
pub const NR_MBIND: u32 = 237;
/// `__NR_set_mempolicy`.
pub const NR_SET_MEMPOLICY: u32 = 238;
/// `__NR_get_mempolicy`.
pub const NR_GET_MEMPOLICY: u32 = 239;
/// `__NR_mq_open`.
pub const NR_MQ_OPEN: u32 = 240;
/// `__NR_mq_unlink`.
pub const NR_MQ_UNLINK: u32 = 241;
/// `__NR_mq_timedsend`.
pub const NR_MQ_TIMEDSEND: u32 = 242;
/// `__NR_mq_timedreceive`.
pub const NR_MQ_TIMEDRECEIVE: u32 = 243;
/// `__NR_mq_notify`.
pub const NR_MQ_NOTIFY: u32 = 244;
/// `__NR_mq_getsetattr`.
pub const NR_MQ_GETSETATTR: u32 = 245;
/// `__NR_kexec_load`.
pub const NR_KEXEC_LOAD: u32 = 246;
/// `__NR_waitid`.
pub const NR_WAITID: u32 = 247;
/// `__NR_add_key`.
pub const NR_ADD_KEY: u32 = 248;
/// `__NR_request_key`.
pub const NR_REQUEST_KEY: u32 = 249;
/// `__NR_keyctl`.
pub const NR_KEYCTL: u32 = 250;
/// `__NR_ioprio_set`.
pub const NR_IOPRIO_SET: u32 = 251;
/// `__NR_ioprio_get`.
pub const NR_IOPRIO_GET: u32 = 252;
/// `__NR_inotify_init`.
pub const NR_INOTIFY_INIT: u32 = 253;
/// `__NR_inotify_add_watch`.
pub const NR_INOTIFY_ADD_WATCH: u32 = 254;
/// `__NR_inotify_rm_watch`.
pub const NR_INOTIFY_RM_WATCH: u32 = 255;
/// `__NR_migrate_pages`.
pub const NR_MIGRATE_PAGES: u32 = 256;
/// `__NR_openat`.
pub const NR_OPENAT: u32 = 257;
/// `__NR_mkdirat`.
pub const NR_MKDIRAT: u32 = 258;
/// `__NR_mknodat`.
pub const NR_MKNODAT: u32 = 259;
/// `__NR_fchownat`.
pub const NR_FCHOWNAT: u32 = 260;
/// `__NR_futimesat`.
pub const NR_FUTIMESAT: u32 = 261;
/// `__NR_newfstatat`.
pub const NR_NEWFSTATAT: u32 = 262;
/// `__NR_unlinkat`.
pub const NR_UNLINKAT: u32 = 263;
/// `__NR_renameat`.
pub const NR_RENAMEAT: u32 = 264;
/// `__NR_linkat`.
pub const NR_LINKAT: u32 = 265;
/// `__NR_symlinkat`.
pub const NR_SYMLINKAT: u32 = 266;
/// `__NR_readlinkat`.
pub const NR_READLINKAT: u32 = 267;
/// `__NR_fchmodat`.
pub const NR_FCHMODAT: u32 = 268;
/// `__NR_faccessat`.
pub const NR_FACCESSAT: u32 = 269;
/// `__NR_pselect6`.
pub const NR_PSELECT6: u32 = 270;
/// `__NR_ppoll`.
pub const NR_PPOLL: u32 = 271;
/// `__NR_unshare`.
pub const NR_UNSHARE: u32 = 272;
/// `__NR_set_robust_list`.
pub const NR_SET_ROBUST_LIST: u32 = 273;
/// `__NR_get_robust_list`.
pub const NR_GET_ROBUST_LIST: u32 = 274;
/// `__NR_splice`.
pub const NR_SPLICE: u32 = 275;
/// `__NR_tee`.
pub const NR_TEE: u32 = 276;
/// `__NR_sync_file_range`.
pub const NR_SYNC_FILE_RANGE: u32 = 277;
/// `__NR_vmsplice`.
pub const NR_VMSPLICE: u32 = 278;
/// `__NR_move_pages`.
pub const NR_MOVE_PAGES: u32 = 279;
/// `__NR_utimensat`.
pub const NR_UTIMENSAT: u32 = 280;
/// `__NR_epoll_pwait`.
pub const NR_EPOLL_PWAIT: u32 = 281;
/// `__NR_signalfd`.
pub const NR_SIGNALFD: u32 = 282;
/// `__NR_timerfd_create`.
pub const NR_TIMERFD_CREATE: u32 = 283;
/// `__NR_eventfd`.
pub const NR_EVENTFD: u32 = 284;
/// `__NR_fallocate`.
pub const NR_FALLOCATE: u32 = 285;
/// `__NR_timerfd_settime`.
pub const NR_TIMERFD_SETTIME: u32 = 286;
/// `__NR_timerfd_gettime`.
pub const NR_TIMERFD_GETTIME: u32 = 287;
/// `__NR_accept4`.
pub const NR_ACCEPT4: u32 = 288;
/// `__NR_signalfd4`.
pub const NR_SIGNALFD4: u32 = 289;
/// `__NR_eventfd2`.
pub const NR_EVENTFD2: u32 = 290;
/// `__NR_epoll_create1`.
pub const NR_EPOLL_CREATE1: u32 = 291;
/// `__NR_dup3`.
pub const NR_DUP3: u32 = 292;
/// `__NR_pipe2`.
pub const NR_PIPE2: u32 = 293;
/// `__NR_inotify_init1`.
pub const NR_INOTIFY_INIT1: u32 = 294;
/// `__NR_preadv`.
pub const NR_PREADV: u32 = 295;
/// `__NR_pwritev`.
pub const NR_PWRITEV: u32 = 296;
/// `__NR_rt_tgsigqueueinfo`.
pub const NR_RT_TGSIGQUEUEINFO: u32 = 297;
/// `__NR_perf_event_open`.
pub const NR_PERF_EVENT_OPEN: u32 = 298;
/// `__NR_recvmmsg`.
pub const NR_RECVMMSG: u32 = 299;
/// `__NR_fanotify_init`.
pub const NR_FANOTIFY_INIT: u32 = 300;
/// `__NR_fanotify_mark`.
pub const NR_FANOTIFY_MARK: u32 = 301;
/// `__NR_prlimit64`.
pub const NR_PRLIMIT64: u32 = 302;
/// `__NR_name_to_handle_at`.
pub const NR_NAME_TO_HANDLE_AT: u32 = 303;
/// `__NR_open_by_handle_at`.
pub const NR_OPEN_BY_HANDLE_AT: u32 = 304;
/// `__NR_clock_adjtime`.
pub const NR_CLOCK_ADJTIME: u32 = 305;
/// `__NR_syncfs`.
pub const NR_SYNCFS: u32 = 306;
/// `__NR_sendmmsg`.
pub const NR_SENDMMSG: u32 = 307;
/// `__NR_setns`.
pub const NR_SETNS: u32 = 308;
/// `__NR_getcpu`.
pub const NR_GETCPU: u32 = 309;
/// `__NR_process_vm_readv`.
pub const NR_PROCESS_VM_READV: u32 = 310;
/// `__NR_process_vm_writev`.
pub const NR_PROCESS_VM_WRITEV: u32 = 311;
/// `__NR_kcmp`.
pub const NR_KCMP: u32 = 312;
/// `__NR_finit_module`.
pub const NR_FINIT_MODULE: u32 = 313;
/// `__NR_sched_setattr`.
pub const NR_SCHED_SETATTR: u32 = 314;
/// `__NR_sched_getattr`.
pub const NR_SCHED_GETATTR: u32 = 315;
/// `__NR_renameat2`.
pub const NR_RENAMEAT2: u32 = 316;
/// `__NR_seccomp`.
pub const NR_SECCOMP: u32 = 317;
/// `__NR_getrandom`.
pub const NR_GETRANDOM: u32 = 318;
/// `__NR_memfd_create`.
pub const NR_MEMFD_CREATE: u32 = 319;
/// `__NR_kexec_file_load`.
pub const NR_KEXEC_FILE_LOAD: u32 = 320;
/// `__NR_bpf`.
pub const NR_BPF: u32 = 321;
/// `__NR_execveat`.
pub const NR_EXECVEAT: u32 = 322;
/// `__NR_userfaultfd`.
pub const NR_USERFAULTFD: u32 = 323;
/// `__NR_membarrier`.
pub const NR_MEMBARRIER: u32 = 324;
/// `__NR_mlock2`.
pub const NR_MLOCK2: u32 = 325;
/// `__NR_copy_file_range`.
pub const NR_COPY_FILE_RANGE: u32 = 326;
/// `__NR_preadv2`.
pub const NR_PREADV2: u32 = 327;
/// `__NR_pwritev2`.
pub const NR_PWRITEV2: u32 = 328;
/// `__NR_pkey_mprotect`.
pub const NR_PKEY_MPROTECT: u32 = 329;
/// `__NR_pkey_alloc`.
pub const NR_PKEY_ALLOC: u32 = 330;
/// `__NR_pkey_free`.
pub const NR_PKEY_FREE: u32 = 331;
/// `__NR_statx`.
pub const NR_STATX: u32 = 332;
/// `__NR_io_pgetevents`.
pub const NR_IO_PGETEVENTS: u32 = 333;
/// `__NR_rseq`.
pub const NR_RSEQ: u32 = 334;
/// `__NR_uretprobe`.
pub const NR_URETPROBE: u32 = 335;
/// `__NR_uprobe`.
pub const NR_UPROBE: u32 = 336;
/// `__NR_pidfd_send_signal`.
pub const NR_PIDFD_SEND_SIGNAL: u32 = 424;
/// `__NR_io_uring_setup`.
pub const NR_IO_URING_SETUP: u32 = 425;
/// `__NR_io_uring_enter`.
pub const NR_IO_URING_ENTER: u32 = 426;
/// `__NR_io_uring_register`.
pub const NR_IO_URING_REGISTER: u32 = 427;
/// `__NR_open_tree`.
pub const NR_OPEN_TREE: u32 = 428;
/// `__NR_move_mount`.
pub const NR_MOVE_MOUNT: u32 = 429;
/// `__NR_fsopen`.
pub const NR_FSOPEN: u32 = 430;
/// `__NR_fsconfig`.
pub const NR_FSCONFIG: u32 = 431;
/// `__NR_fsmount`.
pub const NR_FSMOUNT: u32 = 432;
/// `__NR_fspick`.
pub const NR_FSPICK: u32 = 433;
/// `__NR_pidfd_open`.
pub const NR_PIDFD_OPEN: u32 = 434;
/// `__NR_clone3`.
pub const NR_CLONE3: u32 = 435;
/// `__NR_close_range`.
pub const NR_CLOSE_RANGE: u32 = 436;
/// `__NR_openat2`.
pub const NR_OPENAT2: u32 = 437;
/// `__NR_pidfd_getfd`.
pub const NR_PIDFD_GETFD: u32 = 438;
/// `__NR_faccessat2`.
pub const NR_FACCESSAT2: u32 = 439;
/// `__NR_process_madvise`.
pub const NR_PROCESS_MADVISE: u32 = 440;
/// `__NR_epoll_pwait2`.
pub const NR_EPOLL_PWAIT2: u32 = 441;
/// `__NR_mount_setattr`.
pub const NR_MOUNT_SETATTR: u32 = 442;
/// `__NR_landlock_create_ruleset`.
pub const NR_LANDLOCK_CREATE_RULESET: u32 = 444;
/// `__NR_landlock_add_rule`.
pub const NR_LANDLOCK_ADD_RULE: u32 = 445;
/// `__NR_landlock_restrict_self`.
pub const NR_LANDLOCK_RESTRICT_SELF: u32 = 446;
/// `__NR_memfd_secret`.
pub const NR_MEMFD_SECRET: u32 = 447;
/// `__NR_process_mrelease`.
pub const NR_PROCESS_MRELEASE: u32 = 448;
/// `__NR_futex_waitv`.
pub const NR_FUTEX_WAITV: u32 = 449;
/// `__NR_set_mempolicy_home_node`.
pub const NR_SET_MEMPOLICY_HOME_NODE: u32 = 450;
/// `__NR_cachestat`.
pub const NR_CACHESTAT: u32 = 451;
/// `__NR_fchmodat2`.
pub const NR_FCHMODAT2: u32 = 452;
/// `__NR_map_shadow_stack`.
pub const NR_MAP_SHADOW_STACK: u32 = 453;
/// `__NR_futex_wake`.
pub const NR_FUTEX_WAKE: u32 = 454;
/// `__NR_futex_wait`.
pub const NR_FUTEX_WAIT: u32 = 455;
/// `__NR_futex_requeue`.
pub const NR_FUTEX_REQUEUE: u32 = 456;
/// `__NR_statmount`.
pub const NR_STATMOUNT: u32 = 457;
/// `__NR_listmount`.
pub const NR_LISTMOUNT: u32 = 458;
/// `__NR_lsm_get_self_attr`.
pub const NR_LSM_GET_SELF_ATTR: u32 = 459;
/// `__NR_lsm_set_self_attr`.
pub const NR_LSM_SET_SELF_ATTR: u32 = 460;
/// `__NR_lsm_list_modules`.
pub const NR_LSM_LIST_MODULES: u32 = 461;
/// `__NR_mseal`.
pub const NR_MSEAL: u32 = 462;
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
    ("__NR_rt_sigreturn", NR_RT_SIGRETURN),
    ("__NR_ioctl", NR_IOCTL),
    ("__NR_pread64", NR_PREAD64),
    ("__NR_pwrite64", NR_PWRITE64),
    ("__NR_readv", NR_READV),
    ("__NR_writev", NR_WRITEV),
    ("__NR_access", NR_ACCESS),
    ("__NR_pipe", NR_PIPE),
    ("__NR_select", NR_SELECT),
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
    ("__NR_alarm", NR_ALARM),
    ("__NR_setitimer", NR_SETITIMER),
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
    ("__NR_vfork", NR_VFORK),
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
    ("__NR_uselib", NR_USELIB),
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
    ("__NR_modify_ldt", NR_MODIFY_LDT),
    ("__NR_pivot_root", NR_PIVOT_ROOT),
    ("__NR__sysctl", NR__SYSCTL),
    ("__NR_prctl", NR_PRCTL),
    ("__NR_arch_prctl", NR_ARCH_PRCTL),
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
    ("__NR_iopl", NR_IOPL),
    ("__NR_ioperm", NR_IOPERM),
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
    ("__NR_tuxcall", NR_TUXCALL),
    ("__NR_security", NR_SECURITY),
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
    ("__NR_time", NR_TIME),
    ("__NR_futex", NR_FUTEX),
    ("__NR_sched_setaffinity", NR_SCHED_SETAFFINITY),
    ("__NR_sched_getaffinity", NR_SCHED_GETAFFINITY),
    ("__NR_set_thread_area", NR_SET_THREAD_AREA),
    ("__NR_io_setup", NR_IO_SETUP),
    ("__NR_io_destroy", NR_IO_DESTROY),
    ("__NR_io_getevents", NR_IO_GETEVENTS),
    ("__NR_io_submit", NR_IO_SUBMIT),
    ("__NR_io_cancel", NR_IO_CANCEL),
    ("__NR_get_thread_area", NR_GET_THREAD_AREA),
    ("__NR_lookup_dcookie", NR_LOOKUP_DCOOKIE),
    ("__NR_epoll_create", NR_EPOLL_CREATE),
    ("__NR_epoll_ctl_old", NR_EPOLL_CTL_OLD),
    ("__NR_epoll_wait_old", NR_EPOLL_WAIT_OLD),
    ("__NR_remap_file_pages", NR_REMAP_FILE_PAGES),
    ("__NR_getdents64", NR_GETDENTS64),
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
    ("__NR_exit_group", NR_EXIT_GROUP),
    ("__NR_epoll_wait", NR_EPOLL_WAIT),
    ("__NR_epoll_ctl", NR_EPOLL_CTL),
    ("__NR_tgkill", NR_TGKILL),
    ("__NR_utimes", NR_UTIMES),
    ("__NR_vserver", NR_VSERVER),
    ("__NR_mbind", NR_MBIND),
    ("__NR_set_mempolicy", NR_SET_MEMPOLICY),
    ("__NR_get_mempolicy", NR_GET_MEMPOLICY),
    ("__NR_mq_open", NR_MQ_OPEN),
    ("__NR_mq_unlink", NR_MQ_UNLINK),
    ("__NR_mq_timedsend", NR_MQ_TIMEDSEND),
    ("__NR_mq_timedreceive", NR_MQ_TIMEDRECEIVE),
    ("__NR_mq_notify", NR_MQ_NOTIFY),
    ("__NR_mq_getsetattr", NR_MQ_GETSETATTR),
    ("__NR_kexec_load", NR_KEXEC_LOAD),
    ("__NR_waitid", NR_WAITID),
    ("__NR_add_key", NR_ADD_KEY),
    ("__NR_request_key", NR_REQUEST_KEY),
    ("__NR_keyctl", NR_KEYCTL),
    ("__NR_ioprio_set", NR_IOPRIO_SET),
    ("__NR_ioprio_get", NR_IOPRIO_GET),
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
    ("__NR_set_robust_list", NR_SET_ROBUST_LIST),
    ("__NR_get_robust_list", NR_GET_ROBUST_LIST),
    ("__NR_splice", NR_SPLICE),
    ("__NR_tee", NR_TEE),
    ("__NR_sync_file_range", NR_SYNC_FILE_RANGE),
    ("__NR_vmsplice", NR_VMSPLICE),
    ("__NR_move_pages", NR_MOVE_PAGES),
    ("__NR_utimensat", NR_UTIMENSAT),
    ("__NR_epoll_pwait", NR_EPOLL_PWAIT),
    ("__NR_signalfd", NR_SIGNALFD),
    ("__NR_timerfd_create", NR_TIMERFD_CREATE),
    ("__NR_eventfd", NR_EVENTFD),
    ("__NR_fallocate", NR_FALLOCATE),
    ("__NR_timerfd_settime", NR_TIMERFD_SETTIME),
    ("__NR_timerfd_gettime", NR_TIMERFD_GETTIME),
    ("__NR_accept4", NR_ACCEPT4),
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
    ("__NR_getcpu", NR_GETCPU),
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
    ("__NR_kexec_file_load", NR_KEXEC_FILE_LOAD),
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
    ("__NR_uretprobe", NR_URETPROBE),
    ("__NR_uprobe", NR_UPROBE),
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
    fn table_has_every_number_in_order() {
        assert_eq!(ALL.len(), 375);
        assert_eq!(ALL.first(), Some(&("__NR_read", NR_READ)));
        assert_eq!(ALL.last(), Some(&("__NR_mseal", NR_MSEAL)));
        assert_eq!(NR_READ, 0);
        assert_eq!(NR_WRITE, 1);
        assert_eq!(NR_CLOSE, 3);
        assert_eq!(NR_EXIT_GROUP, 231);
        assert_eq!(NR_READLINKAT, 267);
        assert_eq!(NR_STATMOUNT, 457);
        assert_eq!(NR_MSEAL, 462);
    }

    #[test]
    fn table_names_are_unique() {
        let mut names: Vec<&str> = ALL.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }
}
