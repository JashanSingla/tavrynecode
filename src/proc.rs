use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::sync::Mutex;
use std::thread;

#[cfg(target_os = "linux")]
mod linux_pty;

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub(crate) struct ProcessJob(isize);

#[cfg(windows)]
impl ProcessJob {
    pub(crate) fn for_child(child: &std::process::Child) -> Option<Self> {
        #[repr(C)]
        struct BasicLimit {
            per_process_user_time_limit: i64,
            per_job_user_time_limit: i64,
            limit_flags: u32,
            minimum_working_set_size: usize,
            maximum_working_set_size: usize,
            active_process_limit: u32,
            affinity: usize,
            priority_class: u32,
            scheduling_class: u32,
        }
        #[repr(C)]
        struct IoCounters {
            read_operation_count: u64,
            write_operation_count: u64,
            other_operation_count: u64,
            read_transfer_count: u64,
            write_transfer_count: u64,
            other_transfer_count: u64,
        }
        #[repr(C)]
        struct ExtendedLimit {
            basic: BasicLimit,
            io: IoCounters,
            process_memory_limit: usize,
            job_memory_limit: usize,
            peak_process_memory_used: usize,
            peak_job_memory_used: usize,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn CreateJobObjectW(attrs: *const std::ffi::c_void, name: *const u16) -> isize;
            fn SetInformationJobObject(
                job: isize,
                class: u32,
                info: *const std::ffi::c_void,
                len: u32,
            ) -> i32;
            fn AssignProcessToJobObject(job: isize, proc: isize) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
        const JOB_OBJECT_LIMIT_BREAKAWAY_OK: u32 = 0x0800;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job == 0 {
                return None;
            }
            let mut info: ExtendedLimit = std::mem::zeroed();
            info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            let ok_info = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                &info as *const ExtendedLimit as *const std::ffi::c_void,
                std::mem::size_of::<ExtendedLimit>() as u32,
            );
            let ok_assign = if ok_info != 0 {
                AssignProcessToJobObject(job, child.as_raw_handle() as isize)
            } else {
                0
            };
            if ok_assign == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }

    pub(crate) fn terminate_and_close(mut self) {
        self.terminate_inner();
    }

    fn pids(&self) -> Vec<u32> {
        if self.0 == 0 {
            return Vec::new();
        }
        #[repr(C)]
        struct JobPidList {
            assigned: u32,
            in_list: u32,
            pids: [usize; 64],
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn QueryInformationJobObject(
                job: isize,
                class: u32,
                info: *mut std::ffi::c_void,
                len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }
        const JOB_OBJECT_BASIC_PROCESS_ID_LIST: u32 = 3;
        unsafe {
            let mut list: JobPidList = std::mem::zeroed();
            if QueryInformationJobObject(
                self.0,
                JOB_OBJECT_BASIC_PROCESS_ID_LIST,
                &mut list as *mut JobPidList as *mut std::ffi::c_void,
                std::mem::size_of::<JobPidList>() as u32,
                std::ptr::null_mut(),
            ) == 0
            {
                return Vec::new();
            }
            let count = (list.in_list as usize).min(list.pids.len());
            list.pids[..count].iter().map(|&p| p as u32).collect()
        }
    }

    pub(crate) fn working_set_mb(&self) -> f64 {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn CloseHandle(handle: isize) -> i32;
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const PROCESS_VM_READ: u32 = 0x0010;
        let mut total_bytes: u64 = 0;
        for pid in self.pids() {
            unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
                if h != 0 {
                    if let Some(ws) = crate::boot::handle_working_set_bytes(h) {
                        total_bytes = total_bytes.saturating_add(ws as u64);
                    }
                    CloseHandle(h);
                }
            }
        }
        total_bytes as f64 / (1024.0 * 1024.0)
    }

    /// Non-destructively trims cold resident RAM pages across the entire Job Object and
    /// optionally engages Windows EcoQoS (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`).
    /// The agent remains 100% live and connected.
    pub(crate) fn set_thermal_state(&self, trim_ws: bool, eco_qos: Option<bool>) -> usize {
        #[repr(C)]
        struct PowerThrottlingState {
            version: u32,
            control_mask: u32,
            state_mask: u32,
        }
        #[repr(C)]
        struct MemoryPriorityInformation {
            memory_priority: u32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn SetProcessWorkingSetSize(proc: isize, min_sz: usize, max_sz: usize) -> i32;
            fn SetProcessInformation(
                proc: isize,
                class: u32,
                info: *const std::ffi::c_void,
                len: u32,
            ) -> i32;
            fn SetPriorityClass(proc: isize, class: u32) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        const PROCESS_SET_QUOTA: u32 = 0x0100;
        const PROCESS_SET_INFORMATION: u32 = 0x0200;
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const PROCESS_MEMORY_PRIORITY: u32 = 0;
        const PROCESS_POWER_THROTTLING: u32 = 4;
        const EXECUTION_SPEED: u32 = 0x1;
        // Keep idle memory priority at BELOW_NORMAL (4) instead of LOW (2) so live ACP IPC buffers aren't paged to disk.
        const MEMORY_PRIORITY_BELOW_NORMAL: u32 = 4;
        const MEMORY_PRIORITY_NORMAL: u32 = 5;
        const NORMAL_PRIORITY_CLASS: u32 = 0x0020;

        let access = PROCESS_QUERY_LIMITED_INFORMATION
            | if trim_ws { PROCESS_SET_QUOTA } else { 0 }
            | if eco_qos.is_some() {
                PROCESS_SET_INFORMATION
            } else {
                0
            };
        let mut touched = 0usize;
        for pid in self.pids() {
            unsafe {
                let h = OpenProcess(access, 0, pid);
                if h != 0 {
                    if let Some(eco) = eco_qos {
                        let pt = PowerThrottlingState {
                            version: 1,
                            control_mask: EXECUTION_SPEED,
                            state_mask: if eco { EXECUTION_SPEED } else { 0 },
                        };
                        let _ = SetProcessInformation(
                            h,
                            PROCESS_POWER_THROTTLING,
                            &pt as *const PowerThrottlingState as *const std::ffi::c_void,
                            std::mem::size_of::<PowerThrottlingState>() as u32,
                        );
                        let mp = MemoryPriorityInformation {
                            memory_priority: if eco {
                                MEMORY_PRIORITY_BELOW_NORMAL
                            } else {
                                MEMORY_PRIORITY_NORMAL
                            },
                        };
                        let _ = SetProcessInformation(
                            h,
                            PROCESS_MEMORY_PRIORITY,
                            &mp as *const MemoryPriorityInformation as *const std::ffi::c_void,
                            std::mem::size_of::<MemoryPriorityInformation>() as u32,
                        );
                        if !eco {
                            let _ = SetPriorityClass(h, NORMAL_PRIORITY_CLASS);
                        }
                    }
                    if trim_ws {
                        let _ = SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
                    }
                    CloseHandle(h);
                    touched += 1;
                }
            }
        }
        touched
    }

    fn terminate_inner(&mut self) {
        if self.0 == 0 {
            return;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn TerminateJobObject(job: isize, exit_code: u32) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        unsafe {
            TerminateJobObject(self.0, 1);
            CloseHandle(self.0);
        }
        self.0 = 0;
    }
}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        self.terminate_inner();
    }
}

struct ProcEntry {
    pid: u32,
    stdin: Option<ChildStdin>,
    #[cfg(target_os = "linux")]
    pty: Option<std::fs::File>,
    exited: Arc<AtomicBool>,
    #[cfg(windows)]
    job: Option<Arc<Mutex<Option<ProcessJob>>>>,
}

#[cfg(windows)]
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn GetExitCodeProcess(proc: isize, code: *mut u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid as i32, 0) == 0 }
}

pub enum ProcEvent {
    Output { id: u32, text: String, err: bool },
    Exit { id: u32, code: Option<i32> },
}

pub struct Procs {
    next: u32,
    tx: UnboundedSender<ProcEvent>,
    running: HashMap<u32, ProcEntry>,
}

#[cfg(windows)]
fn resume_process_threads(pid: u32) -> bool {
    #[repr(C)]
    struct ThreadEntry32 {
        dw_size: u32,
        cnt_usage: u32,
        th32_thread_id: u32,
        th32_owner_process_id: u32,
        tp_base_pri: i32,
        tp_delta_pri: i32,
        dw_flags: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Thread32First(snap: isize, entry: *mut ThreadEntry32) -> i32;
        fn Thread32Next(snap: isize, entry: *mut ThreadEntry32) -> i32;
        fn OpenThread(access: u32, inherit: i32, tid: u32) -> isize;
        fn ResumeThread(thread: isize) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TH32CS_SNAPTHREAD: u32 = 0x0000_0004;
    const THREAD_SUSPEND_RESUME: u32 = 0x0002;
    const INVALID_HANDLE_VALUE: isize = -1;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == 0 || snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: ThreadEntry32 = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ThreadEntry32>() as u32;
        let mut resumed = false;
        if Thread32First(snap, &mut entry) != 0 {
            loop {
                if entry.th32_owner_process_id == pid {
                    let th = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32_thread_id);
                    if th != 0 {
                        if ResumeThread(th) != u32::MAX {
                            resumed = true;
                        }
                        CloseHandle(th);
                    }
                }
                if Thread32Next(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        resumed
    }
}

#[cfg(windows)]
pub(crate) fn terminate_process_tree(root_pid: u32) {
    if root_pid == 0 {
        return;
    }
    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snap: isize, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snap: isize, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn TerminateProcess(proc: isize, code: u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const INVALID_HANDLE_VALUE: isize = -1;
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut root_alive = false;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != 0 && snap != INVALID_HANDLE_VALUE {
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    if entry.th32_process_id == root_pid {
                        root_alive = true;
                    }
                    children
                        .entry(entry.th32_parent_process_id)
                        .or_default()
                        .push(entry.th32_process_id);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }
    let mut targets = Vec::new();
    let mut stack = vec![root_pid];
    let mut seen = std::collections::HashSet::from([root_pid]);
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if seen.insert(kid) {
                    targets.push(kid);
                    stack.push(kid);
                }
            }
        }
    }
    if root_alive {
        targets.push(root_pid);
    }
    for pid in targets {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h != 0 {
                TerminateProcess(h, 1);
                CloseHandle(h);
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn terminate_process_tree(root_pid: u32) {
    if root_pid == 0 {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe {
        let pg = -(root_pid as i32);
        let _ = kill(pg, 15);
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    if pid_is_alive(root_pid) {
        unsafe {
            let pg = -(root_pid as i32);
            let _ = kill(pg, 9);
        }
    }
}

impl Drop for Procs {
    fn drop(&mut self) {
        self.kill_all();
    }
}

pub fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShellProfile {
    Cmd,
    PowerShell,
    GitBash,
    Wsl,
    Bash,
    Zsh,
    Sh,
}

impl ShellProfile {
    pub fn default_for(wsl_workspace: bool) -> Self {
        if wsl_workspace {
            return Self::Wsl;
        }
        #[cfg(windows)]
        {
            Self::Cmd
        }
        #[cfg(not(windows))]
        {
            static UNIX_DEFAULT: std::sync::OnceLock<ShellProfile> = std::sync::OnceLock::new();
            *UNIX_DEFAULT.get_or_init(|| {
                let shell = std::env::var("SHELL").unwrap_or_default();
                let name = Path::new(&shell)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                match name.as_str() {
                    "zsh" => Self::Zsh,
                    "bash" => Self::Bash,
                    _ => Self::Sh,
                }
            })
        }
    }

    pub fn available() -> &'static [ShellProfile] {
        static SHELLS: std::sync::OnceLock<Vec<ShellProfile>> = std::sync::OnceLock::new();
        SHELLS.get_or_init(|| {
            #[cfg(windows)]
            {
                let mut out = vec![Self::Cmd];
                if pwsh_available() || crate::term::on_path("powershell") {
                    out.push(Self::PowerShell);
                }
                if git_bash_path().is_some() {
                    out.push(Self::GitBash);
                }
                if crate::term::on_path("wsl") {
                    out.push(Self::Wsl);
                }
                out
            }
            #[cfg(not(windows))]
            {
                let mut out = Vec::with_capacity(3);
                let def = Self::default_for(false);
                out.push(def);
                for cand in [Self::Zsh, Self::Bash, Self::Sh] {
                    if out.contains(&cand) {
                        continue;
                    }
                    let bin = match cand {
                        Self::Zsh => "zsh",
                        Self::Bash => "bash",
                        _ => "sh",
                    };
                    if crate::term::on_path(bin)
                        || Path::new(&format!("/bin/{bin}")).is_file()
                        || Path::new(&format!("/usr/bin/{bin}")).is_file()
                    {
                        out.push(cand);
                    }
                }
                out
            }
        })
    }

    pub fn tab_name(self) -> &'static str {
        match self {
            Self::Cmd => "cmd",
            Self::PowerShell => {
                #[cfg(windows)]
                {
                    if pwsh_available() {
                        "pwsh"
                    } else {
                        "powershell"
                    }
                }
                #[cfg(not(windows))]
                {
                    "pwsh"
                }
            }
            Self::GitBash | Self::Bash => "bash",
            Self::Wsl => "wsl",
            Self::Zsh => "zsh",
            Self::Sh => "sh",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cmd => "Command Prompt",
            Self::PowerShell => "PowerShell",
            Self::GitBash => "Git Bash",
            Self::Wsl => "WSL",
            Self::Bash => "Bash",
            Self::Zsh => "Zsh",
            Self::Sh => "Shell (sh)",
        }
    }

    pub fn is_posix(self) -> bool {
        matches!(
            self,
            Self::GitBash | Self::Wsl | Self::Bash | Self::Zsh | Self::Sh
        )
    }
}

#[cfg(windows)]
fn pwsh_available() -> bool {
    static HAS_PWSH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS_PWSH.get_or_init(|| crate::term::on_path("pwsh"))
}

#[cfg(windows)]
fn git_bash_path() -> Option<&'static std::path::Path> {
    static GIT_BASH: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    GIT_BASH
        .get_or_init(|| {
            let mut candidates = Vec::new();
            for var in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(base) = std::env::var_os(var) {
                    let b = std::path::PathBuf::from(base);
                    candidates.push(b.join("Git").join("bin").join("bash.exe"));
                    candidates.push(b.join("Git").join("usr").join("bin").join("bash.exe"));
                }
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                let b = std::path::PathBuf::from(local).join("Programs").join("Git");
                candidates.push(b.join("bin").join("bash.exe"));
                candidates.push(b.join("usr").join("bin").join("bash.exe"));
            }
            if let Some(path_env) = std::env::var_os("PATH") {
                for dir in std::env::split_paths(&path_env) {
                    if dir.join("git.exe").is_file() {
                        if let Some(parent) = dir.parent() {
                            candidates.push(parent.join("bin").join("bash.exe"));
                            candidates.push(parent.join("usr").join("bin").join("bash.exe"));
                        }
                    }
                }
            }
            candidates.into_iter().find(|p| p.is_file())
        })
        .as_deref()
}

pub fn posix_env_prefix(env: &HashMap<String, String>) -> String {
    let mut keys: Vec<&String> = env.keys().collect();
    keys.sort();
    let mut out = String::new();
    for k in keys {
        let valid = !k.is_empty()
            && k.bytes().enumerate().all(|(i, b)| {
                b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit())
            });
        if !valid {
            continue;
        }
        let val = env[k].replace('\'', "'\\''");
        out.push_str(&format!("export {k}='{val}'; "));
    }
    out
}

pub fn shell_command_for(
    profile: ShellProfile,
    line: &str,
    env: &HashMap<String, String>,
) -> Command {
    let mut cmd = match profile {
        ShellProfile::Cmd => {
            #[cfg(windows)]
            {
                let mut c = command("cmd.exe");
                c.raw_arg(format!("/d /s /c \"chcp 65001>nul & {line}\""));
                c
            }
            #[cfg(not(windows))]
            {
                let mut c = command("sh");
                c.args(["-c", line]);
                c
            }
        }
        ShellProfile::PowerShell => {
            #[cfg(windows)]
            let exe = if pwsh_available() {
                "pwsh"
            } else {
                "powershell"
            };
            #[cfg(not(windows))]
            let exe = "pwsh";
            let mut c = command(exe);
            let script = format!(
                "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [Console]::OutputEncoding; {line}"
            );
            c.args(["-NoLogo", "-NoProfile", "-Command", &script]);
            c
        }
        ShellProfile::GitBash => {
            #[cfg(windows)]
            let exe = git_bash_path()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "bash".to_string());
            #[cfg(not(windows))]
            let exe = "bash".to_string();
            let mut c = command(&exe);
            c.args(["-c", line]);
            c
        }
        ShellProfile::Wsl => {
            let mut c = command("wsl.exe");
            let full = if env.is_empty() {
                line.to_string()
            } else {
                format!("{}{line}", posix_env_prefix(env))
            };
            c.args(["--", "sh", "-lc", &full]);
            return c;
        }
        ShellProfile::Bash => {
            let mut c = command("bash");
            c.args(["-c", line]);
            c
        }
        ShellProfile::Zsh => {
            let mut c = command("zsh");
            c.args(["-c", line]);
            c
        }
        ShellProfile::Sh => {
            let mut c = command("sh");
            c.args(["-c", line]);
            c
        }
    };
    if !env.is_empty() {
        cmd.envs(env);
    }
    cmd
}

pub fn shell_command(line: &str) -> Command {
    #[cfg(windows)]
    {
        let mut c = command("cmd.exe");
        c.raw_arg(format!("/d /s /c \"chcp 65001>nul & {line}\""));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = command("sh");
        c.args(["-c", line]);
        c
    }
}

pub fn python(workspace: Option<&Path>) -> String {
    if let Some(ws) = workspace {
        for venv in [".venv", "venv", "env"] {
            let p = if cfg!(windows) {
                ws.join(venv).join("Scripts").join("python.exe")
            } else {
                ws.join(venv).join("bin").join("python")
            };
            if p.is_file() {
                return p.to_string_lossy().into_owned();
            }
        }
    }
    if cfg!(windows) {
        static PY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *PY.get_or_init(|| crate::term::on_path("py")) {
            return "py".into();
        }
        "python".into()
    } else {
        "python3".into()
    }
}

impl Procs {
    pub fn new() -> (Self, UnboundedReceiver<ProcEvent>) {
        let (tx, rx) = unbounded();
        (
            Self {
                next: 0,
                tx,
                running: HashMap::new(),
            },
            rx,
        )
    }

    pub fn is_running(&self, id: u32) -> bool {
        self.running.contains_key(&id)
    }

    /// Non-blocking liveness check that catches exited processes even before `ProcEvent::Exit` drains.
    pub fn is_alive(&self, id: u32) -> bool {
        let Some(entry) = self.running.get(&id) else {
            return false;
        };
        if entry.exited.load(Ordering::Acquire) {
            return false;
        }
        #[cfg(windows)]
        {
            pid_is_alive(entry.pid)
        }
        #[cfg(not(windows))]
        {
            true
        }
    }

    pub fn spawn(&mut self, cmd: Command, cwd: Option<&Path>) -> Result<u32, String> {
        self.spawn_inner(cmd, cwd, false, None, false)
    }

    pub fn spawn_terminal(&mut self, cmd: Command, cwd: Option<&Path>) -> Result<u32, String> {
        self.spawn_inner(cmd, cwd, false, None, true)
    }

    /// Spawns an AI agent in an isolated process group & Job Object while keeping full host PATH/workspace access.
    pub fn spawn_isolated(
        &mut self,
        cmd: Command,
        cwd: Option<&Path>,
        agent_tag: &str,
    ) -> Result<u32, String> {
        self.spawn_inner(cmd, cwd, true, Some(agent_tag), false)
    }

    fn spawn_inner(
        &mut self,
        mut cmd: Command,
        cwd: Option<&Path>,
        isolated: bool,
        agent_tag: Option<&str>,
        terminal: bool,
    ) -> Result<u32, String> {
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        if isolated {
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_SUSPENDED lets us bind the
            // Job Object before the agent executes a single instruction or spawns any child.
            cmd.creation_flags(0x0800_0000 | 0x0000_0200 | 0x0000_0004);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");
        if terminal {
            cmd.env("TERM", "xterm-256color")
                .env("CLICOLOR", "1")
                .env("CARGO_TERM_COLOR", "always")
                .env("GIT_PAGER", "cat")
                .env("PAGER", "cat");
        } else {
            cmd.env("CARGO_TERM_COLOR", "never");
        }
        if isolated {
            cmd.env("FLUXCODE_AGENT_ENV", "1")
                .env("FLUXCODE_HOST_PID", std::process::id().to_string());
            if let Some(tag) = agent_tag {
                cmd.env("FLUXCODE_AGENT_ID", tag);
            }
        }
        let exited = Arc::new(AtomicBool::new(false));
        // Only user terminals get a dedicated controlling tty. Agents and
        // output tasks continue to use separate pipes.
        #[cfg(target_os = "linux")]
        let pty = terminal
            .then(|| linux_pty::attach(&mut cmd, exited.clone()))
            .transpose()
            .map_err(|e| format!("Could not open a terminal: {e}"))?;
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        drop(cmd); // Don't keep the slave descriptors alive in the parent.
        #[cfg(windows)]
        let job = if isolated {
            let job = ProcessJob::for_child(&child);
            if !resume_process_threads(child.id()) {
                let _ = child.kill();
                drop(job);
                return Err("failed to resume isolated agent process".into());
            }
            job.map(|j| Arc::new(Mutex::new(Some(j))))
        } else {
            None
        };
        self.next += 1;
        let id = self.next;
        let pid = child.id();
        let mut readers = Vec::with_capacity(2);
        if let Some(stdout) = child.stdout.take() {
            readers.push(pump(self.tx.clone(), id, false, stdout));
        }
        if let Some(stderr) = child.stderr.take() {
            readers.push(pump(self.tx.clone(), id, true, stderr));
        }
        #[cfg(target_os = "linux")]
        let pty = pty.map(|(master, reader)| {
            readers.push(pump(self.tx.clone(), id, false, reader));
            master
        });
        #[cfg(windows)]
        let exit_job = job.clone();
        self.running.insert(
            id,
            ProcEntry {
                pid,
                stdin: child.stdin.take(),
                #[cfg(target_os = "linux")]
                pty,
                exited: exited.clone(),
                #[cfg(windows)]
                job,
            },
        );
        let tx = self.tx.clone();
        thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            exited.store(true, Ordering::Release);
            if isolated {
                // Wait briefly for final output; if a grandchild inherited stdout/stderr, terminate the job so Exit never hangs.
                let drain = |ms: u64| {
                    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
                    while !readers.iter().all(|r| r.is_finished())
                        && std::time::Instant::now() < until
                    {
                        thread::sleep(std::time::Duration::from_millis(15));
                    }
                };
                drain(250);
                if !readers.iter().all(|r| r.is_finished()) {
                    #[cfg(windows)]
                    {
                        if let Some(ref slot) = exit_job {
                            if let Ok(mut g) = slot.lock() {
                                if let Some(j) = g.take() {
                                    j.terminate_and_close();
                                }
                            }
                        }
                        terminate_process_tree(pid);
                    }
                    drain(250);
                }
                for r in readers {
                    if r.is_finished() {
                        let _ = r.join();
                    }
                }
            } else {
                for r in readers {
                    let _ = r.join();
                }
            }
            let _ = tx.unbounded_send(ProcEvent::Exit { id, code });
        });
        Ok(id)
    }

    pub fn forget(&mut self, id: u32) {
        self.running.remove(&id);
    }

    /// Writes `text` to the process stdin; returns `false` and closes the handle on broken pipe or exited process.
    pub fn write_stdin(&mut self, id: u32, text: &str) -> bool {
        let Some(entry) = self.running.get_mut(&id) else {
            return false;
        };
        if entry.exited.load(Ordering::Acquire) {
            entry.stdin = None;
            return false;
        }
        #[cfg(target_os = "linux")]
        if let Some(master) = entry.pty.as_mut() {
            // Nonblocking: a busy child must not stall the editor on paste.
            return master.write_all(text.as_bytes()).is_ok();
        }
        let Some(stdin) = entry.stdin.as_mut() else {
            return false;
        };
        if stdin.write_all(text.as_bytes()).is_ok() && stdin.flush().is_ok() {
            true
        } else {
            entry.stdin = None;
            false
        }
    }

    pub fn job_working_set_mb(&self, id: u32) -> f64 {
        #[cfg(windows)]
        {
            self.running
                .get(&id)
                .and_then(|e| e.job.as_ref())
                .and_then(|j| j.lock().ok())
                .and_then(|g| g.as_ref().map(ProcessJob::working_set_mb))
                .unwrap_or(0.0)
        }
        #[cfg(not(windows))]
        {
            let _ = id;
            0.0
        }
    }

    /// Non-destructively trims cold working-set RAM and optionally enables Windows EcoQoS on a live agent job.
    pub fn cool_job(&self, id: u32, trim_ws: bool, eco_qos: Option<bool>) -> usize {
        #[cfg(windows)]
        {
            self.running
                .get(&id)
                .and_then(|e| e.job.as_ref())
                .and_then(|j| j.lock().ok())
                .and_then(|g| g.as_ref().map(|job| job.set_thermal_state(trim_ws, eco_qos)))
                .unwrap_or(0)
        }
        #[cfg(not(windows))]
        {
            let _ = (id, trim_ws, eco_qos);
            0
        }
    }

    /// Restores full CPU clocks and normal priority on a live agent job before dispatching a turn.
    pub fn wake_job(&self, id: u32) {
        let _ = self.cool_job(id, false, Some(false));
    }

    pub fn kill_all(&mut self) {
        let ids: Vec<u32> = self.running.keys().copied().collect();
        for id in ids {
            self.kill(id);
        }
    }

    pub fn kill(&mut self, id: u32) {
        let Some(mut entry) = self.running.remove(&id) else {
            return;
        };
        #[cfg(target_os = "linux")]
        if entry.pty.is_some() {
            // setsid made this child a group leader; closing the tab must also
            // stop a foreground pipeline, not just the shell waiting for it.
            if !entry.exited.swap(true, Ordering::AcqRel) {
                unsafe { libc::killpg(entry.pid as libc::pid_t, libc::SIGKILL) };
            }
            return;
        }
        entry.exited.store(true, Ordering::Release);
        drop(entry.stdin.take());
        #[cfg(windows)]
        {
            if let Some(slot) = entry.job.take() {
                if let Ok(mut g) = slot.lock() {
                    if let Some(job) = g.take() {
                        job.terminate_and_close();
                    }
                }
            }
            // Sweep any process or child still lingering under this PID (fast pure-Win32 snapshot).
            terminate_process_tree(entry.pid);
        }
        #[cfg(not(windows))]
        let _ = command("kill")
            .args(["-9", &entry.pid.to_string()])
            .status();
    }
}

fn pump(
    tx: UnboundedSender<ProcEvent>,
    id: u32,
    err: bool,
    mut pipe: impl Read + Send + 'static,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut buf = [0u8; 16384];
        let mut carry: Vec<u8> = Vec::new();
        loop {
            let n = match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            if carry.is_empty() {
                if let Ok(s) = std::str::from_utf8(&buf[..n]) {
                    if tx
                        .unbounded_send(ProcEvent::Output {
                            id,
                            text: s.to_owned(),
                            err,
                        })
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
            }
            carry.extend_from_slice(&buf[..n]);
            let valid = match std::str::from_utf8(&carry) {
                Ok(_) => carry.len(),
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                Err(_) => carry.len(),
            };
            let text = String::from_utf8_lossy(&carry[..valid]).into_owned();
            if valid == carry.len() {
                carry.clear();
                if carry.capacity() > 32_768 {
                    carry.shrink_to(4096);
                }
            } else {
                carry.drain(..valid);
            }
            if tx
                .unbounded_send(ProcEvent::Output { id, text, err })
                .is_err()
            {
                break;
            }
        }
        if !carry.is_empty() {
            let _ = tx.unbounded_send(ProcEvent::Output {
                id,
                text: String::from_utf8_lossy(&carry).into_owned(),
                err,
            });
        }
    })
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            match it.peek() {
                Some('[') => {
                    it.next();
                    while let Some(&n) = it.peek() {
                        it.next();
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(n) = it.next() {
                        if n == '\u{7}' || n == '\u{1b}' {
                            break;
                        }
                    }
                }
                _ => {
                    it.next();
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{posix_env_prefix, shell_command_for, ShellProfile};
    use std::collections::HashMap;

    #[test]
    fn strips_colours() {
        assert_eq!(super::strip_ansi("\u{1b}[31mred\u{1b}[0m ok\r"), "red ok");
    }

    #[test]
    fn shell_profile_commands_and_posix_env_escaping() {
        let mut env = HashMap::new();
        env.insert("FOO".to_string(), "bar'baz".to_string());
        env.insert("BAD-NAME".to_string(), "ignored".to_string());
        assert_eq!(posix_env_prefix(&env), "export FOO='bar'\\''baz'; ");

        let ps = shell_command_for(ShellProfile::PowerShell, "Get-Date", &HashMap::new());
        let ps_args: Vec<String> = ps
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(ps_args[0..3], ["-NoLogo", "-NoProfile", "-Command"]);
        assert!(ps_args[3].contains("Get-Date"));

        let wsl = shell_command_for(ShellProfile::Wsl, "echo $FOO", &env);
        let wsl_args: Vec<String> = wsl
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(wsl_args[0..3], ["--", "sh", "-lc"]);
        assert_eq!(wsl_args[3], "export FOO='bar'\\''baz'; echo $FOO");

        assert!(!ShellProfile::available().is_empty());
        assert!(ShellProfile::GitBash.is_posix());
        assert!(!ShellProfile::Cmd.is_posix());
        assert!(!ShellProfile::PowerShell.is_posix());
    }

    #[cfg(windows)]
    #[test]
    fn isolated_job_terminates_spawned_process_and_children() {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn GetExitCodeProcess(proc: isize, code: *mut u32) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        let is_alive = |pid: u32| -> bool {
            unsafe {
                let h = OpenProcess(0x0400, 0, pid); // PROCESS_QUERY_INFORMATION
                if h == 0 {
                    return false;
                }
                let mut code = 0u32;
                let ok = GetExitCodeProcess(h, &mut code) != 0;
                CloseHandle(h);
                ok && code == 259 // STILL_ACTIVE
            }
        };
        let (mut procs, _rx) = super::Procs::new();
        let mut cmd = super::command("cmd.exe");
        cmd.args(["/d", "/c", "ping -n 30 127.0.0.1 >nul"]);
        let id = procs
            .spawn_isolated(cmd, None, "test-agent")
            .expect("spawn isolated");
        let entry = procs.running.get(&id).expect("entry tracked");
        assert!(
            entry.job.is_some(),
            "isolated agent must hold a Windows Job Object"
        );
        let pid = entry.pid;
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert!(is_alive(pid), "resumed process should be running");
        let ws_before = procs.job_working_set_mb(id);
        assert!(ws_before > 0.0, "job working set should report positive MB");
        assert!(
            procs.cool_job(id, true, Some(true)) >= 1,
            "cooling should touch job processes"
        );
        procs.wake_job(id);
        assert!(
            is_alive(pid),
            "cooling and waking must keep process 100% alive"
        );
        procs.kill(id);
        assert!(!procs.is_running(id));
        assert!(!procs.is_alive(id));
        assert!(!procs.write_stdin(id, "ping\n"));
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(!is_alive(pid), "terminated job process must not linger");
    }

    #[cfg(windows)]
    #[test]
    fn isolated_exit_fires_even_when_grandchild_inherits_pipes() {
        let (mut procs, mut rx) = super::Procs::new();
        let mut cmd = super::command("cmd.exe");
        // Spawn a background grandchild inheriting stdout/stderr, then exit root immediately.
        cmd.args(["/d", "/c", "start /b ping -n 20 127.0.0.1 >nul & exit 0"]);
        let id = procs
            .spawn_isolated(cmd, None, "test-grandchild")
            .expect("spawn isolated");
        let start = std::time::Instant::now();
        let mut saw_exit = false;
        while start.elapsed() < std::time::Duration::from_secs(3) {
            match rx.try_recv() {
                Ok(super::ProcEvent::Exit { id: eid, .. }) if eid == id => {
                    saw_exit = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        assert!(
            saw_exit,
            "ProcEvent::Exit must fire promptly even if a grandchild inherited stdout/stderr"
        );
        assert!(!procs.is_alive(id));
        assert!(!procs.write_stdin(id, "{}\n"));
    }
}
