//! The Windows backend (RFC 011 §3, §7; REQ-CONF-005): the worker is
//! spawned by the runtime inside an **AppContainer** without network
//! capabilities (clauses F and N through the container SID and the ACEs of
//! `acl`), in a **Job Object** with kill-on-close, breakaway forbidden and
//! the memory and process-count limits (K, M, C), under a **restricted,
//! low-integrity token** where the system accepts one together with the
//! container (P; the container's lowbox token is restricted by construction
//! otherwise), with an explicit environment (E). Windows is the one platform
//! where the parent must act, because the container and the token are
//! attributes of process creation; the worker still reports what it finds
//! itself in (`inspect`), so the status is never the parent's assumption.
//! The parent's ends of the worker's pipes are synchronous files
//! ([`PipeEnd`]), never the standard library's child-stream types.
//!
//! This is the one place in the crate that calls foreign functions; every
//! `unsafe` block is justified (REQ-CONF-010).

#![allow(unsafe_code)]

pub mod acl;

#[cfg(test)]
mod tests;

use super::ConfinementSpec;
use mimlys_core::confine::ClauseState;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::ExitStatus;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, LocalFree,
    SetHandleInformation, WAIT_FAILED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    CreateRestrictedToken, CreateWellKnownSid, DISABLE_MAX_PRIVILEGE, EqualSid, FreeSid,
    GetLengthSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
    IsTokenRestricted, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SECURITY_MAX_SID_SIZE,
    SID_AND_ATTRIBUTES, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenCapabilities, TokenIntegrityLevel, TokenIsAppContainer, WinCapabilityInternetClientSid,
    WinLowLabelSid,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
    JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectCpuRateControlInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::SystemServices::{SE_GROUP_ENABLED, SE_GROUP_INTEGRITY};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW,
    CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetExitCodeProcess, GetProcessTimes, InitializeProcThreadAttributeList, OpenProcessToken,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

/// An owned Job Object handle.
pub struct Job {
    handle: HANDLE,
}

// SAFETY: a Job Object handle is a kernel object reference that may be used from any thread.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    /// Creates an anonymous job with kill-on-close; breakaway flags are not set, so no child may leave it.
    pub fn new() -> Result<Self, String> {
        Self::with_limits(None, None, None)
    }

    /// A job with kill-on-close and, when given, the tree's memory ceiling
    /// (LIM-H2, clause M), its process count (LIM-H3, clause C) and its CPU
    /// rate (LIM-H7, the CPU part of clause C: `cpu::job_cpu_rate`, a share
    /// of **the whole machine** in hundredths of a percent). A rate
    /// the system refuses leaves the job without one and the job otherwise
    /// whole: the part is then reported unavailable by the worker, which reads
    /// its own job back, and the tier never changes because of it.
    pub fn with_limits(
        memory_bytes: Option<u64>,
        max_processes: Option<u32>,
        cpu_rate: Option<u32>,
    ) -> Result<Self, String> {
        // SAFETY: CreateJobObjectW takes optional security attributes (null means default) and an
        // optional name (null means anonymous); it returns a null handle on failure, checked below.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a zeroed JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid value of this plain C struct.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(bytes) = memory_bytes {
            info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
            info.JobMemoryLimit = usize::try_from(bytes).unwrap_or(usize::MAX);
        }
        if let Some(count) = max_processes {
            info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            info.BasicLimitInformation.ActiveProcessLimit = count;
        }
        // SAFETY: the pointer and the length describe one fully initialised struct of the class given.
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            // SAFETY: the handle was returned by CreateJobObjectW and is closed exactly once.
            unsafe { CloseHandle(handle) };
            return Err(format!("SetInformationJobObject failed: {err}"));
        }
        if let Some(rate) = cpu_rate
            && let Err(e) = set_cpu_rate(handle, rate)
        {
            tracing::warn!(target: "mimlys_worker", "the CPU rate of the worker's job was not set: {e}");
        }
        Ok(Self { handle })
    }

    /// The CPU rate the job holds, read back from the system: `Some` only
    /// when a hard cap is in force (hundredths of a percent of the machine).
    pub fn cpu_rate(&self) -> Option<u32> {
        query_cpu_rate(self.handle)
    }

    /// Puts a process (and so its descendants) into the job.
    fn assign_handle(&self, process: HANDLE) -> Result<(), String> {
        // SAFETY: both handles are valid for the duration of the call.
        let ok = unsafe { AssignProcessToJobObject(self.handle, process) };
        if ok == 0 {
            return Err(format!(
                "AssignProcessToJobObject failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    /// The job's handle as a number, for the daemon's check of its own tree: only valid while the
    /// job lives (`daemon_pipe::process_in_any_job` refuses on an error of the system's).
    pub fn raw(&self) -> usize {
        self.handle as usize
    }

    /// Terminates every process in the job.
    pub fn kill(&mut self) {
        // SAFETY: the job handle is valid until Drop closes it.
        unsafe { TerminateJobObject(self.handle, 1) };
    }

    /// The number of processes still in the job, when the system answers.
    pub fn active_processes(&self) -> Option<u32> {
        // SAFETY: a zeroed JOBOBJECT_BASIC_ACCOUNTING_INFORMATION is a valid value of this plain C struct.
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the job handle is valid until Drop closes it; the buffer matches the class.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(info.ActiveProcesses)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed exactly once; kill-on-close ends the tree.
        unsafe { CloseHandle(self.handle) };
    }
}

/// The parent's end of a child's pipe: a plain synchronous handle, read and
/// written with `ReadFile` and `WriteFile`. The standard library's
/// `ChildStdin`, `ChildStdout` and `ChildStderr` are not used here: they
/// perform alertable overlapped I/O (`ReadFileEx`, `WriteFileEx` and
/// `SleepEx`), which is correct only for the overlapped named pipes the
/// library creates itself and stalls on an anonymous `CreatePipe` handle
/// after its first transfers.
pub type PipeEnd = std::fs::File;

/// A process started by [`spawn`]: its handle and its piped streams.
pub struct RawChild {
    process: OwnedHandle,
    pid: u32,
    /// The child's standard input, until taken.
    pub stdin: Option<PipeEnd>,
    /// The child's standard output, until taken.
    pub stdout: Option<PipeEnd>,
    /// The child's standard error, until taken.
    pub stderr: Option<PipeEnd>,
}

impl RawChild {
    /// The process id.
    pub fn id(&self) -> u32 {
        self.pid
    }

    /// The exit status when the process has ended, else `None`.
    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::ExitStatusExt;
        let handle = self.process.as_raw_handle() as HANDLE;
        // SAFETY: the process handle is owned by this value and valid; a zero wait is a poll.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => {}
            WAIT_FAILED => return Err(std::io::Error::last_os_error()),
            _ => return Ok(None),
        }
        let mut code: u32 = 0;
        // SAFETY: the handle is valid and `code` is a valid out pointer.
        if unsafe { GetExitCodeProcess(handle, &mut code) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        // The process handle is signalled, so the process has ended and the
        // code is final, whatever it is: a tool may exit with 259, the value
        // `STILL_ACTIVE` stands for while it runs, and reading that as "still
        // running" after the wait made the worker wait for ever (handoff 011n).
        Ok(Some(ExitStatus::from_raw(code)))
    }

    /// The process's kernel and user CPU time so far, in milliseconds: zero
    /// of both means it never ran an instruction.
    pub fn cpu_times_ms(&self) -> Option<(u64, u64)> {
        use std::os::windows::io::AsRawHandle;
        let handle = self.process.as_raw_handle() as HANDLE;
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: the handle is valid and every out pointer refers to a live FILETIME.
        let ok =
            unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
        if ok == 0 {
            return None;
        }
        let ms = |t: FILETIME| {
            ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) / 10_000
        };
        Some((ms(kernel), ms(user)))
    }

    /// Waits for the process to end.
    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Terminates the process (not its tree; the job does that).
    pub fn kill(&mut self) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the process handle is owned by this value and valid.
        if unsafe { TerminateProcess(self.process.as_raw_handle() as HANDLE, 1) } == 0 {
            let err = std::io::Error::last_os_error();
            if self.try_wait()?.is_some() {
                return Ok(());
            }
            return Err(err);
        }
        Ok(())
    }
}

/// How to start a process (RFC 011 §3).
pub struct SpawnOptions<'a> {
    /// The program, an absolute path.
    pub program: &'a Path,
    /// Its arguments.
    pub args: &'a [String],
    /// The explicit environment (clause E).
    pub env: &'a [(String, String)],
    /// The working directory.
    pub current_dir: Option<&'a Path>,
    /// The AppContainer to run in, as its SID, and whether the internet
    /// client capability is granted (the dependency step only).
    pub container: Option<(&'a [u8], bool)>,
    /// Capability SIDs the container's token carries besides the network one:
    /// the task's own, for a worker made for one task (handoff 011o).
    pub capabilities: &'a [Vec<u8>],
    /// The job to belong to before the first instruction runs.
    pub job: Option<&'a Job>,
    /// Try a restricted, low-integrity primary token first (clause P).
    pub restricted_token: bool,
    /// What the process's standard input is.
    pub stdin: Stdin,
}

/// The process's standard input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stdin {
    /// A pipe the parent writes (the worker's frames).
    Piped,
    /// A pipe whose parent end is closed before the process exists: a read
    /// finds the end of the input at once (a host tool).
    Closed,
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// One argument quoted the way the C runtime parses it.
fn quote_arg(arg: &str, out: &mut Vec<u16>) {
    let needs = arg.is_empty() || arg.chars().any(|c| matches!(c, ' ' | '\t' | '"' | '\n'));
    if needs {
        out.push(b'"' as u16);
    }
    let mut backslashes = 0;
    for c in arg.encode_utf16() {
        if c == b'\\' as u16 {
            backslashes += 1;
            out.push(c);
            continue;
        }
        if c == b'"' as u16 {
            out.extend(std::iter::repeat_n(b'\\' as u16, backslashes + 1));
        }
        backslashes = 0;
        out.push(c);
    }
    if needs {
        out.extend(std::iter::repeat_n(b'\\' as u16, backslashes));
        out.push(b'"' as u16);
    }
}

fn command_line(program: &Path, args: &[String]) -> Vec<u16> {
    let mut line = Vec::new();
    quote_arg(&program.to_string_lossy(), &mut line);
    for a in args {
        line.push(b' ' as u16);
        quote_arg(a, &mut line);
    }
    line.push(0);
    line
}

fn environment_block(env: &[(String, String)]) -> Vec<u16> {
    let mut entries: Vec<&(String, String)> = env.iter().collect();
    entries.sort_by_key(|a| a.0.to_uppercase());
    let mut block = Vec::new();
    for (k, v) in entries {
        block.extend(k.encode_utf16());
        block.push(b'=' as u16);
        block.extend(v.encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}

/// The two ends of an anonymous pipe, each owned from the moment the system
/// returned it: an error on any path closes whatever exists (handoff 011n).
struct Pipe {
    read: OwnedHandle,
    write: OwnedHandle,
}

/// An inheritable anonymous pipe; the parent's end stops being inheritable.
/// `step` names the pipe for the fault injection of the tests.
fn pipe(parent_reads: bool, step: &'static str) -> Result<Pipe, String> {
    use std::os::windows::io::AsRawHandle;
    inject(step)?;
    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let mut read: HANDLE = std::ptr::null_mut();
    let mut write: HANDLE = std::ptr::null_mut();
    // SAFETY: both out pointers are valid; the attributes struct is fully initialised.
    // 4 MiB: a frame of up to twice LIM-S4 must not block its writer on a child that stopped reading.
    if unsafe { CreatePipe(&mut read, &mut write, &attrs, 4 << 20) } == 0 {
        return Err(format!(
            "CreatePipe failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    // SAFETY: CreatePipe returned both handles for the caller to own; each is owned exactly once from here.
    let (read, write) = unsafe {
        (
            OwnedHandle::from_raw_handle(read as _),
            OwnedHandle::from_raw_handle(write as _),
        )
    };
    inject("handle_flag")?;
    let parent_end = if parent_reads { &read } else { &write };
    // SAFETY: the handle was just returned by CreatePipe and is valid.
    if unsafe { SetHandleInformation(parent_end.as_raw_handle() as HANDLE, HANDLE_FLAG_INHERIT, 0) }
        == 0
    {
        return Err(format!(
            "SetHandleInformation failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(Pipe { read, write })
}

/// Fault injection of the tests (handoff 011n item 6): the step named in
/// `FAIL_AT` fails with an error, so that every error path of `spawn` is run.
/// Nothing in a build that is not a unit test.
#[cfg(test)]
pub(crate) static FAIL_AT: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

/// See the test build's `inject`.
#[cfg(not(test))]
fn inject(_step: &'static str) -> Result<(), String> {
    Ok(())
}

/// Fails with an error when `step` is the one the test asked to fail.
#[cfg(test)]
fn inject(step: &'static str) -> Result<(), String> {
    match *FAIL_AT.lock().unwrap() {
        Some(wanted) if wanted == step => Err(format!("injected failure at {step}")),
        _ => Ok(()),
    }
}

/// A process attribute list in memory aligned for it (a `u64` buffer: a list
/// holds pointers, and a byte buffer promises no alignment), deleted when it
/// goes out of scope, on every path.
struct AttributeList {
    buffer: Vec<u64>,
}

impl AttributeList {
    fn new(attribute_count: u32) -> Result<Self, String> {
        inject("attribute_list")?;
        let mut size: usize = 0;
        // SAFETY: a null list with a size out pointer asks for the size, which is the documented first call.
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), attribute_count, 0, &mut size)
        };
        let mut buffer = vec![0u64; size.div_ceil(8).max(1)];
        // SAFETY: the buffer has the size the system asked for, and the alignment of a `u64`.
        if unsafe {
            InitializeProcThreadAttributeList(
                buffer.as_mut_ptr().cast(),
                attribute_count,
                0,
                &mut size,
            )
        } == 0
        {
            return Err(format!(
                "InitializeProcThreadAttributeList failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self { buffer })
    }

    fn as_ptr(&mut self) -> *mut std::ffi::c_void {
        self.buffer.as_mut_ptr().cast()
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the list was initialised in `new` and is deleted exactly once.
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

/// A primary token restricted to no privileges at low integrity, from this
/// process's own token (clause P). `None` when the system refuses: the
/// caller then spawns with its own token and the worker reports the fact.
fn restricted_low_token() -> Option<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo-handle of the current process is always valid; `token` is a valid out pointer.
    let ok = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE
                | TOKEN_QUERY
                | TOKEN_ASSIGN_PRIMARY
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID,
            &mut token,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the handle was returned by OpenProcessToken and is owned from here on.
    let token = unsafe { OwnedHandle::from_raw_handle(token as _) };
    let mut restricted: HANDLE = std::ptr::null_mut();
    // SAFETY: the source handle is valid; no SIDs or privileges are listed (null pointers with zero counts).
    let ok = unsafe {
        use std::os::windows::io::AsRawHandle;
        CreateRestrictedToken(
            token.as_raw_handle() as HANDLE,
            DISABLE_MAX_PRIVILEGE,
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            &mut restricted,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the handle was returned by CreateRestrictedToken and is owned from here on.
    let restricted = unsafe { OwnedHandle::from_raw_handle(restricted as _) };
    let low = well_known_sid(WinLowLabelSid)?;
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: low.as_ptr() as PSID,
            Attributes: SE_GROUP_INTEGRITY as u32,
        },
    };
    // SAFETY: the label points at a SID buffer that outlives the call; the length covers the struct and the SID.
    let ok = unsafe {
        use std::os::windows::io::AsRawHandle;
        SetTokenInformation(
            restricted.as_raw_handle() as HANDLE,
            TokenIntegrityLevel,
            (&label as *const TOKEN_MANDATORY_LABEL).cast(),
            (std::mem::size_of::<TOKEN_MANDATORY_LABEL>() + low.len()) as u32,
        )
    };
    (ok != 0).then_some(restricted)
}

/// A well-known SID as bytes.
fn well_known_sid(kind: i32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; SECURITY_MAX_SID_SIZE as usize];
    let mut len = buf.len() as u32;
    // SAFETY: the buffer is SECURITY_MAX_SID_SIZE bytes, the documented maximum; `len` is in and out.
    let ok = unsafe {
        CreateWellKnownSid(
            kind,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if ok == 0 {
        return None;
    }
    buf.truncate(len as usize);
    Some(buf)
}

/// Copies a SID the system allocated into owned bytes.
fn copy_sid(sid: PSID) -> Vec<u8> {
    // SAFETY: the SID pointer came from the system and is valid for GetLengthSid.
    let len = unsafe { GetLengthSid(sid) } as usize;
    let mut bytes = vec![0u8; len];
    // SAFETY: `len` bytes are readable at `sid`; the destination has `len` bytes.
    unsafe { std::ptr::copy_nonoverlapping(sid as *const u8, bytes.as_mut_ptr(), len) };
    bytes
}

/// The AppContainer profile name for a data directory (RFC 011 §3; handoff
/// 011o, D1): keyed on the directory's **identity** (the volume and the file
/// id of the directory itself, as the permission lock is), so that every
/// spelling of one directory is one container. Where the directory cannot be
/// opened (it does not exist yet), the spelling of 0.10 stands in; the
/// commands that make the container have created the directory first.
pub fn profile_name(data_dir: &Path) -> String {
    match acl::identity_of(data_dir) {
        Ok((volume, file_id)) => super::acl_rules::profile_name_for_identity(volume, file_id),
        Err(_) => legacy_profile_name(data_dir),
    }
}

/// The AppContainer profiles of mimlys's that exist for this user, whichever data directory made
/// them (REQ-CONF-008): the names in the folder the system keeps a profile's data in
/// (`%LOCALAPPDATA%\Packages\<name>`) that are a mimlys profile's name ([`is_profile_name`]).
/// A profile of another program is never listed. Sorted.
///
/// [`is_profile_name`]: super::acl_rules::is_profile_name
pub fn mimlys_profiles() -> Vec<String> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(Path::new(&local).join("Packages")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| super::acl_rules::is_profile_name(name))
        .collect();
    names.sort();
    names
}

/// The name 0.10 and earlier gave the container: the configured spelling's
/// hash (see [`profile_name`]), to find and remove what that container held.
pub fn legacy_profile_name(data_dir: &Path) -> String {
    super::acl_rules::profile_name_for_spelling(&data_dir.to_string_lossy())
}

/// The capability SID derived from a name (`DeriveCapabilitySidsFromName`; the
/// first of the capability SIDs, `S-1-15-3-1024-...`): the same SID for the
/// same name on every machine, and no profile or registration behind it.
pub fn derive_capability(name: &str) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::DeriveCapabilitySidsFromName;
    let name_w = wide(OsStr::new(name));
    let mut groups: *mut PSID = std::ptr::null_mut();
    let mut group_count = 0u32;
    let mut capabilities: *mut PSID = std::ptr::null_mut();
    let mut capability_count = 0u32;
    // SAFETY: the name is null-terminated UTF-16; the four out pointers are valid; the arrays and their SIDs are allocated by the system and freed below.
    let ok = unsafe {
        DeriveCapabilitySidsFromName(
            name_w.as_ptr(),
            &mut groups,
            &mut group_count,
            &mut capabilities,
            &mut capability_count,
        )
    };
    if ok == 0 {
        return Err(format!(
            "DeriveCapabilitySidsFromName({name}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let first = if capability_count > 0 && !capabilities.is_null() {
        // SAFETY: the array holds `capability_count` valid SID pointers.
        Some(copy_sid(unsafe { *capabilities }))
    } else {
        None
    };
    // SAFETY: each SID and each array was allocated by the system for the caller to free once with LocalFree.
    unsafe {
        for i in 0..capability_count as usize {
            LocalFree((*capabilities.add(i)).cast());
        }
        if !capabilities.is_null() {
            LocalFree(capabilities.cast());
        }
        for i in 0..group_count as usize {
            LocalFree((*groups.add(i)).cast());
        }
        if !groups.is_null() {
            LocalFree(groups.cast());
        }
    }
    first.ok_or_else(|| format!("DeriveCapabilitySidsFromName({name}) returned no capability"))
}

/// The capability a task's host tools carry (handoff 011o): derived from the
/// task's identifier alone.
pub fn task_capability(task: &str) -> Result<Vec<u8>, String> {
    derive_capability(&super::acl_rules::task_capability_name(task))
}

/// Creates the AppContainer profile when it does not exist and returns its
/// SID as bytes (the same SID whether created now or earlier).
pub fn ensure_profile(name: &str) -> Result<Vec<u8>, String> {
    let name_w = wide(OsStr::new(name));
    let desc_w = wide(OsStr::new("mimlys worker: confined host tools"));
    let mut sid: PSID = std::ptr::null_mut();
    // SAFETY: the strings are null-terminated UTF-16; no capabilities are given; `sid` is a valid out pointer.
    let hr = unsafe {
        CreateAppContainerProfile(
            name_w.as_ptr(),
            name_w.as_ptr(),
            desc_w.as_ptr(),
            std::ptr::null(),
            0,
            &mut sid,
        )
    };
    let already = hr == hresult_from_win32(ERROR_ALREADY_EXISTS);
    if hr < 0 && !already {
        return Err(format!(
            "CreateAppContainerProfile failed: 0x{:08x}",
            hr as u32
        ));
    }
    if already {
        // SAFETY: the name is null-terminated UTF-16 and `sid` a valid out pointer.
        let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name_w.as_ptr(), &mut sid) };
        if hr < 0 {
            return Err(format!(
                "DeriveAppContainerSidFromAppContainerName failed: 0x{:08x}",
                hr as u32
            ));
        }
    }
    let bytes = copy_sid(sid);
    // SAFETY: the SID was allocated by the system for the caller to free once with FreeSid.
    unsafe { FreeSid(sid) };
    Ok(bytes)
}

/// The SID of the AppContainer profile `name`, derived from the name alone
/// (the same SID whether the profile exists or not). Creates nothing: for the
/// commands that only read (REQ-PERS-013).
pub fn derive_sid(name: &str) -> Result<Vec<u8>, String> {
    let name_w = wide(OsStr::new(name));
    let mut sid: PSID = std::ptr::null_mut();
    // SAFETY: the name is null-terminated UTF-16 and `sid` a valid out pointer.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name_w.as_ptr(), &mut sid) };
    if hr < 0 {
        return Err(format!(
            "DeriveAppContainerSidFromAppContainerName failed: 0x{:08x}",
            hr as u32
        ));
    }
    let bytes = copy_sid(sid);
    // SAFETY: the SID was allocated by the system for the caller to free once with FreeSid.
    unsafe { FreeSid(sid) };
    Ok(bytes)
}

/// The name of the filesystem on the volume that holds `path` (`NTFS`, `ReFS`
/// …), for the storage view (REQ-WS-013). Reads only.
pub fn volume_filesystem(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let path_w = wide(path.as_os_str());
    let mut root = [0u16; 261];
    // SAFETY: `path_w` is null-terminated UTF-16 and `root` has the length passed.
    if unsafe { GetVolumePathNameW(path_w.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return None;
    }
    let mut name = [0u16; 64];
    // SAFETY: `root` is null-terminated (the call above filled it); the optional outputs are null and `name` has the length passed.
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..len]))
}

/// Deletes the AppContainer profile (`toolchain revoke --all`, REQ-CONF-008).
/// A profile that does not exist is already deleted. The permissions its SID
/// holds on directories are removed first, by the caller: deleting the
/// profile does not remove them.
pub fn delete_profile(name: &str) -> Result<(), String> {
    let name_w = wide(OsStr::new(name));
    // SAFETY: the name is a null-terminated UTF-16 string that outlives the call.
    let hr = unsafe { DeleteAppContainerProfile(name_w.as_ptr()) };
    // ERROR_NOT_FOUND (1168): there is no such profile.
    if hr < 0 && hr != hresult_from_win32(1168) {
        return Err(format!(
            "DeleteAppContainerProfile failed: 0x{:08x}",
            hr as u32
        ));
    }
    Ok(())
}

fn hresult_from_win32(code: u32) -> i32 {
    if code == 0 {
        0
    } else {
        ((code & 0x0000_ffff) | 0x8007_0000) as i32
    }
}

/// `S-1-15-2-…`: the SID as text, for records and the status.
pub fn sid_string(sid: &[u8]) -> String {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the SID bytes are a valid SID (copied from the system); `text` receives an allocation freed below.
    if unsafe { ConvertSidToStringSidW(sid.as_ptr() as PSID, &mut text) } == 0 || text.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the string is null-terminated.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` UTF-16 units are readable at `text`.
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
    // SAFETY: the allocation came from ConvertSidToStringSidW and is freed exactly once.
    unsafe { LocalFree(text.cast()) };
    s
}

/// Starts a process suspended, puts it into the job, and only then lets it
/// run, so that nothing escapes the job in the first instructions; the
/// container and the token are process-creation attributes (RFC 011 §3).
/// Every pipe end and handle is owned from the call that made it, so that an
/// error at any step closes what exists (handoff 011n item 6).
pub fn spawn(opts: SpawnOptions<'_>) -> Result<RawChild, String> {
    use std::os::windows::io::AsRawHandle;
    let stdin = pipe(false, "stdin_pipe")?;
    let stdout = pipe(true, "stdout_pipe")?;
    let stderr = pipe(true, "stderr_pipe")?;
    let Pipe {
        read: stdin_read,
        write: stdin_write,
    } = stdin;
    let Pipe {
        read: stdout_read,
        write: stdout_write,
    } = stdout;
    let Pipe {
        read: stderr_read,
        write: stderr_write,
    } = stderr;
    // A tool's standard input is closed at the spawn: the parent's end goes
    // before the child exists, so a read finds the end of the input at once,
    // as `Stdio::null()` gives on Unix (a container cannot open `NUL`).
    let stdin_write = match opts.stdin {
        Stdin::Piped => Some(stdin_write),
        Stdin::Closed => {
            drop(stdin_write);
            None
        }
    };
    let child_handles: [HANDLE; 3] = [
        stdin_read.as_raw_handle() as HANDLE,
        stdout_write.as_raw_handle() as HANDLE,
        stderr_write.as_raw_handle() as HANDLE,
    ];

    let attribute_count = if opts.container.is_some() { 2 } else { 1 };
    let mut list = AttributeList::new(attribute_count)?;
    let list_ptr = list.as_ptr();
    inject("attribute_handles")?;
    // SAFETY: the list is initialised; the handle array outlives the CreateProcess call below.
    if unsafe {
        UpdateProcThreadAttribute(
            list_ptr,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            child_handles.as_ptr().cast(),
            std::mem::size_of::<[HANDLE; 3]>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    } == 0
    {
        return Err(format!(
            "UpdateProcThreadAttribute(handles) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let internet = well_known_sid(WinCapabilityInternetClientSid);
    // The capabilities the token carries: the network one for the dependency
    // step, and the task's own (the SIDs stay alive until the call returns).
    let mut capability_list: Vec<SID_AND_ATTRIBUTES> = Vec::new();
    let mut caps = SECURITY_CAPABILITIES::default();
    if let Some((sid, allow_network)) = opts.container {
        caps.AppContainerSid = sid.as_ptr() as PSID;
        if allow_network && let Some(net) = &internet {
            capability_list.push(SID_AND_ATTRIBUTES {
                Sid: net.as_ptr() as PSID,
                Attributes: SE_GROUP_ENABLED as u32,
            });
        }
        for extra in opts.capabilities {
            capability_list.push(SID_AND_ATTRIBUTES {
                Sid: extra.as_ptr() as PSID,
                Attributes: SE_GROUP_ENABLED as u32,
            });
        }
        if !capability_list.is_empty() {
            caps.Capabilities = capability_list.as_mut_ptr();
            caps.CapabilityCount = capability_list.len() as u32;
        }
        inject("attribute_capabilities")?;
        // SAFETY: `caps` and the SIDs it points at outlive the CreateProcess call below.
        if unsafe {
            UpdateProcThreadAttribute(
                list_ptr,
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                (&caps as *const SECURITY_CAPABILITIES).cast(),
                std::mem::size_of::<SECURITY_CAPABILITIES>(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        } == 0
        {
            return Err(format!(
                "UpdateProcThreadAttribute(capabilities) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
    }

    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = child_handles[0];
    si.StartupInfo.hStdOutput = child_handles[1];
    si.StartupInfo.hStdError = child_handles[2];
    si.lpAttributeList = list_ptr;
    let program_w = wide(opts.program.as_os_str());
    let mut line = command_line(opts.program, opts.args);
    let env_block = environment_block(opts.env);
    let cwd_w = opts.current_dir.map(|d| wide(d.as_os_str()));
    let flags = CREATE_SUSPENDED
        | CREATE_UNICODE_ENVIRONMENT
        | CREATE_NO_WINDOW
        | EXTENDED_STARTUPINFO_PRESENT;
    let mut pi = PROCESS_INFORMATION::default();

    let token = if opts.restricted_token {
        restricted_low_token()
    } else {
        None
    };
    let mut created = false;
    let mut as_user_error: Option<std::io::Error> = None;
    let mut spawn_error = inject("create_process").err().map(std::io::Error::other);
    if spawn_error.is_none() {
        if let Some(token) = &token {
            // SAFETY: every pointer refers to a buffer that lives until the call returns; `pi` is a valid out pointer.
            created = unsafe {
                CreateProcessAsUserW(
                    token.as_raw_handle() as HANDLE,
                    program_w.as_ptr(),
                    line.as_mut_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                    flags,
                    env_block.as_ptr().cast(),
                    cwd_w.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                    &si.StartupInfo,
                    &mut pi,
                )
            } != 0;
            if !created {
                as_user_error = Some(std::io::Error::last_os_error());
            }
        }
        if !created {
            // SAFETY: as above; the caller's own token applies.
            created = unsafe {
                CreateProcessW(
                    program_w.as_ptr(),
                    line.as_mut_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                    flags,
                    env_block.as_ptr().cast(),
                    cwd_w.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                    &si.StartupInfo,
                    &mut pi,
                )
            } != 0;
        }
        if !created {
            spawn_error = Some(std::io::Error::last_os_error());
        }
    }
    // The child's pipe ends are the parent's no longer, whether or not the process exists.
    drop(stdin_read);
    drop(stdout_write);
    drop(stderr_write);
    if let Some(err) = spawn_error {
        // The parent's pipe ends and the attribute list go with the scope.
        return Err(match as_user_error {
            Some(e) => format!(
                "CreateProcessW failed: {err} (CreateProcessAsUserW with the restricted token: {e})"
            ),
            None => format!("CreateProcessW failed: {err}"),
        });
    }
    // SAFETY: CreateProcess returned these handles for the caller to own.
    let process = unsafe { OwnedHandle::from_raw_handle(pi.hProcess as _) };
    // SAFETY: as above.
    let thread = unsafe { OwnedHandle::from_raw_handle(pi.hThread as _) };
    if let Some(job) = opts.job
        && let Err(e) = inject("job_assign").and_then(|()| job.assign_handle(pi.hProcess))
    {
        // SAFETY: the process is suspended and owned; it is ended before it ever ran.
        unsafe { TerminateProcess(pi.hProcess, 1) };
        return Err(e);
    }
    let resumed = inject("resume_thread").and_then(|()| {
        // SAFETY: the thread handle is valid; the process starts running here, already in the job.
        if unsafe { ResumeThread(thread.as_raw_handle() as HANDLE) } == u32::MAX {
            return Err(format!(
                "ResumeThread failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    });
    if let Err(e) = resumed {
        // SAFETY: the process is suspended and owned; it is ended before it ever ran.
        unsafe { TerminateProcess(pi.hProcess, 1) };
        return Err(e);
    }
    drop(thread);
    Ok(RawChild {
        process,
        pid: pi.dwProcessId,
        stdin: stdin_write.map(PipeEnd::from),
        stdout: Some(PipeEnd::from(stdout_read)),
        stderr: Some(PipeEnd::from(stderr_read)),
    })
}

/// What the running process finds itself in: the worker's self-report of
/// clauses F, N, K, P, M and C (RFC 011 §1: detected, never assumed).
pub fn inspect(spec: &ConfinementSpec) -> BTreeMap<String, ClauseState> {
    let mut report = BTreeMap::new();
    let token = own_token();
    let in_container = token
        .as_ref()
        .is_some_and(|t| token_u32(t, TokenIsAppContainer) == Some(1));
    let internet = token
        .as_ref()
        .is_some_and(|t| has_capability(t, WinCapabilityInternetClientSid));
    let low_integrity = token
        .as_ref()
        .and_then(integrity_rid)
        .is_some_and(|rid| rid <= 0x1000);
    let restricted = token.as_ref().is_some_and(|t| {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the token handle is valid.
        (unsafe { IsTokenRestricted(t.as_raw_handle() as HANDLE) }) != 0
    });
    report.insert(
        "F".into(),
        if in_container {
            ClauseState::enforced("appcontainer")
        } else {
            ClauseState::unavailable("not in an AppContainer")
        },
    );
    report.insert(
        "N".into(),
        if !spec.deny_network {
            ClauseState::unavailable("network allowed for the dependency step")
        } else if in_container && !internet {
            ClauseState::enforced("appcontainer")
        } else if in_container {
            ClauseState::unavailable("appcontainer with a network capability")
        } else {
            ClauseState::unavailable("not in an AppContainer")
        },
    );
    report.insert(
        "P".into(),
        match (in_container, low_integrity, restricted) {
            (true, true, true) => ClauseState::enforced("restricted_token+appcontainer"),
            (true, true, false) => ClauseState::enforced("appcontainer"),
            (true, false, _) => ClauseState::unavailable("appcontainer above low integrity"),
            (false, _, _) => ClauseState::unavailable("not in an AppContainer"),
        },
    );
    let job = own_job_limits();
    let (k, m, c) = match job {
        Some(info) => {
            let flags = info.BasicLimitInformation.LimitFlags;
            let kill = flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0;
            let breakaway =
                flags & (JOB_OBJECT_LIMIT_BREAKAWAY_OK | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK) != 0;
            (
                if kill && !breakaway {
                    ClauseState::enforced("job_object")
                } else if breakaway {
                    ClauseState::unavailable("job allows breakaway")
                } else {
                    ClauseState::unavailable("job without kill-on-close")
                },
                if flags & JOB_OBJECT_LIMIT_JOB_MEMORY != 0 && info.JobMemoryLimit > 0 {
                    ClauseState::enforced("job_object")
                } else {
                    ClauseState::unavailable("job memory limit not set")
                },
                if flags & JOB_OBJECT_LIMIT_ACTIVE_PROCESS != 0 {
                    ClauseState::enforced("job_object")
                } else {
                    ClauseState::unavailable("job process limit not set")
                },
            )
        }
        None => (
            ClauseState::unavailable("not in a job"),
            ClauseState::unavailable("not in a job"),
            ClauseState::unavailable("not in a job"),
        ),
    };
    report.insert("K".into(), k);
    report.insert("M".into(), m);
    report.insert("C".into(), c);
    // The CPU part of clause C (REQ-CONF-013), beside the clauses: the rate the
    // worker finds on its own job, which must be the share's conversion.
    let wanted = super::cpu::job_cpu_rate(super::cpu::machine_cores(), spec.cpu_share);
    report.insert(
        mimlys_core::confine::CPU_PART_KEY.into(),
        if spec.cpu_share == 0 {
            ClauseState::unavailable("no_cpu_share_requested")
        } else if job.is_none() {
            ClauseState::unavailable("not in a job")
        } else {
            match query_cpu_rate(std::ptr::null_mut()) {
                Some(rate) if rate == wanted => ClauseState::enforced("job_object"),
                Some(rate) => {
                    ClauseState::unavailable(&format!("job CPU rate is {rate}, not {wanted}"))
                }
                None => ClauseState::unavailable("job CPU rate not set"),
            }
        },
    );
    report
}

fn own_token() -> Option<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo-handle is valid; `token` is a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // SAFETY: the handle was returned by OpenProcessToken and is owned from here on.
    Some(unsafe { OwnedHandle::from_raw_handle(token as _) })
}

fn token_bytes(token: &OwnedHandle, class: i32) -> Option<Vec<u8>> {
    use std::os::windows::io::AsRawHandle;
    let handle = token.as_raw_handle() as HANDLE;
    let mut len: u32 = 0;
    // SAFETY: a null buffer with zero length asks for the size (ERROR_INSUFFICIENT_BUFFER is expected).
    unsafe { GetTokenInformation(handle, class, std::ptr::null_mut(), 0, &mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: the buffer has the size the system asked for.
    if unsafe { GetTokenInformation(handle, class, buf.as_mut_ptr().cast(), len, &mut len) } == 0 {
        return None;
    }
    Some(buf)
}

fn token_u32(token: &OwnedHandle, class: i32) -> Option<u32> {
    let bytes = token_bytes(token, class)?;
    bytes
        .get(..4)
        .map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
}

fn integrity_rid(token: &OwnedHandle) -> Option<u32> {
    let bytes = token_bytes(token, TokenIntegrityLevel)?;
    // SAFETY: the buffer holds a TOKEN_MANDATORY_LABEL whose SID pointer refers into the same buffer.
    let label = unsafe { &*(bytes.as_ptr() as *const TOKEN_MANDATORY_LABEL) };
    let sid = label.Label.Sid;
    if sid.is_null() {
        return None;
    }
    // SAFETY: the SID is valid for the sub-authority queries; the count is at least one for a label SID.
    unsafe {
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(sid, u32::from(count) - 1))
    }
}

fn has_capability(token: &OwnedHandle, kind: i32) -> bool {
    let Some(wanted) = well_known_sid(kind) else {
        return false;
    };
    let Some(bytes) = token_bytes(token, TokenCapabilities) else {
        return false;
    };
    // SAFETY: the buffer holds a TOKEN_GROUPS whose entries follow the count; `GroupCount` entries are valid.
    unsafe {
        let groups = &*(bytes.as_ptr() as *const TOKEN_GROUPS);
        let entries =
            std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
        entries
            .iter()
            .any(|g| EqualSid(g.Sid, wanted.as_ptr() as PSID) != 0)
    }
}

/// Sets a hard CPU cap of `rate` (hundredths of a percent of all processors,
/// 1 to 10 000) on a job.
fn set_cpu_rate(job: HANDLE, rate: u32) -> Result<(), String> {
    // SAFETY: a zeroed JOBOBJECT_CPU_RATE_CONTROL_INFORMATION is a valid value of this plain C struct.
    let mut info: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = unsafe { std::mem::zeroed() };
    info.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
    info.Anonymous.CpuRate = rate;
    // SAFETY: the pointer and the length describe one fully initialised struct of the class given.
    let ok = unsafe {
        SetInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            (&info as *const JOBOBJECT_CPU_RATE_CONTROL_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(format!(
            "SetInformationJobObject (CPU rate) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// The hard CPU cap of a job, or of the calling process's own job when
/// `job` is null: `Some` only when the cap is enabled as a hard cap.
fn query_cpu_rate(job: HANDLE) -> Option<u32> {
    // SAFETY: a zeroed JOBOBJECT_CPU_RATE_CONTROL_INFORMATION is a valid value of this plain C struct.
    let mut info: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the job handle is valid or null (the calling process's job); the buffer matches the class.
    let ok = unsafe {
        QueryInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            (&mut info as *mut JOBOBJECT_CPU_RATE_CONTROL_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
            std::ptr::null_mut(),
        )
    };
    let wanted = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
    if ok == 0 || info.ControlFlags & wanted != wanted {
        return None;
    }
    // SAFETY: with the hard cap enabled the union holds the rate (the weight and the min/max pair are other flags').
    Some(unsafe { info.Anonymous.CpuRate })
}

fn own_job_limits() -> Option<JOBOBJECT_EXTENDED_LIMIT_INFORMATION> {
    let mut in_job: i32 = 0;
    // SAFETY: the pseudo-handle is valid; a null job handle asks about any job; `in_job` is a valid out pointer.
    if unsafe { IsProcessInJob(GetCurrentProcess(), std::ptr::null_mut(), &mut in_job) } == 0
        || in_job == 0
    {
        return None;
    }
    // SAFETY: a zeroed JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid value of this plain C struct.
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a null job handle means the calling process's job; the buffer matches the class.
    let ok = unsafe {
        QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            (&mut info as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(info)
}

/// Creates `path` **with** the protected DACL of the current user alone
/// (REQ-WS-001; `acl::create_protected_dir`: the descriptor goes to
/// `CreateDirectoryW`, so the directory is never visible with the permissions
/// of its parent), after any missing parent; at every call an existing
/// directory is brought to the same DACL (`acl::protect_to_current_user`), as
/// Unix brings the mode to 0700. A directory whose owner is not the current
/// user is refused before anything is written.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    // A refused lock travels as its typed `Refusal` (the commands recognize
    // it by type, `io::Error::get_ref`), any other failure as its text.
    let to_io = |e: acl::AclError| match e {
        acl::AclError::Refused(refusal) => std::io::Error::other(refusal),
        acl::AclError::Untrusted(place) => place.into_io(),
        acl::AclError::Failed(text) => std::io::Error::other(text),
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    acl::create_protected_dir(path).map_err(to_io)?;
    if !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotADirectory,
            format!("{} is not a directory", path.display()),
        ));
    }
    acl::protect_to_current_user(path).map_err(to_io)
}
