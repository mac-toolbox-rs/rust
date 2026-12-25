//! Programs that start programs on classic Mac OS (PowerPC): the C library's `posix_spawn` starts
//! an application, and gives it arguments, an environment, a folder and descriptors when it has
//! the same C library. There is no `fork`, and there are no users, process groups or sessions.
#![forbid(unsafe_op_in_unsafe_fn)]

use libc::{c_char, c_int, pid_t};

use super::common::*;
use crate::ffi::{CStr, CString};
use crate::io::{self, ErrorKind};
use crate::num::NonZero;
use crate::process::StdioPipes;
use crate::sys::{cvt, cvt_nz, cvt_r};
use crate::{fmt, mem, ptr, sys};

////////////////////////////////////////////////////////////////////////////////
// Command
////////////////////////////////////////////////////////////////////////////////

struct FileActions(libc::posix_spawn_file_actions_t);

impl FileActions {
    fn new() -> io::Result<FileActions> {
        let mut actions = FileActions(ptr::null_mut());
        cvt_nz(unsafe { libc::posix_spawn_file_actions_init(&mut actions.0) })?;
        Ok(actions)
    }

    fn dup2(&mut self, from: Option<c_int>, to: c_int) -> io::Result<()> {
        match from {
            Some(fd) => {
                cvt_nz(unsafe { libc::posix_spawn_file_actions_adddup2(&mut self.0, fd, to) })
            }
            None => Ok(()),
        }
    }

    fn chdir(&mut self, folder: &CStr) -> io::Result<()> {
        cvt_nz(unsafe { libc::posix_spawn_file_actions_addchdir_np(&mut self.0, folder.as_ptr()) })
    }
}

impl Drop for FileActions {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { libc::posix_spawn_file_actions_destroy(&mut self.0) };
        }
    }
}

impl Command {
    /// Fails for what this system cannot do, rather than starting the program without it.
    fn check(&mut self) -> io::Result<()> {
        if self.saw_nul() {
            return Err(io::const_error!(
                ErrorKind::InvalidInput,
                "nul byte found in provided data",
            ));
        }
        if self.get_uid().is_some() || self.get_gid().is_some() || self.get_groups().is_some() {
            return Err(io::const_error!(
                ErrorKind::Unsupported,
                "classic Mac OS has no users and groups",
            ));
        }
        if self.get_chroot().is_some() {
            return Err(io::const_error!(
                ErrorKind::Unsupported,
                "chroot is not supported on classic Mac OS",
            ));
        }
        if self.get_pgroup().is_some() || self.get_setsid() {
            return Err(io::const_error!(
                ErrorKind::Unsupported,
                "classic Mac OS has no process groups and sessions",
            ));
        }
        if !self.get_closures().is_empty() {
            return Err(io::const_error!(
                ErrorKind::Unsupported,
                "pre_exec is not supported on classic Mac OS, which has no fork",
            ));
        }
        Ok(())
    }

    /// The program's path for `posix_spawn`, when the child gets a `PATH` of its own: `posix_spawnp`
    /// would look in this program's.
    fn find_in_child_path(&self) -> io::Result<Option<CString>> {
        if !self.env_saw_path() || self.program_is_path() {
            return Ok(None);
        }
        let path = self.get_envs().find(|(name, _)| *name == "PATH").and_then(|(_, value)| value);
        let Some(path) = path else { return Ok(None) };
        let program = self.get_program_cstr().to_bytes();
        for folder in path.as_encoded_bytes().split(|&b| b == b':') {
            let mut file = folder.to_vec();
            if !file.is_empty() {
                file.push(b'/');
            }
            file.extend_from_slice(program);
            let file = CString::new(file)?;
            if unsafe { libc::access(file.as_ptr(), libc::X_OK) } == 0 {
                return Ok(Some(file));
            }
        }
        Err(io::Error::from_raw_os_error(libc::ENOENT))
    }

    pub fn spawn(
        &mut self,
        default: Stdio,
        needs_stdin: bool,
    ) -> io::Result<(Process, StdioPipes)> {
        let envp = self.capture_env();
        self.check()?;
        let found = self.find_in_child_path()?;
        let (ours, theirs) = self.setup_io(default, needs_stdin)?;

        let mut actions = FileActions::new()?;
        actions.dup2(theirs.stdin.fd(), libc::STDIN_FILENO)?;
        actions.dup2(theirs.stdout.fd(), libc::STDOUT_FILENO)?;
        actions.dup2(theirs.stderr.fd(), libc::STDERR_FILENO)?;
        if let Some(folder) = self.get_cwd() {
            actions.chdir(folder)?;
        }

        // Synchronizes the access to `environ`.
        let _env_lock = sys::env::env_read_lock();
        let mut pid: pid_t = 0;
        cvt_nz(unsafe {
            let envp: *const *const c_char = match &envp {
                Some(envp) => envp.as_ptr(),
                None => *sys::env::environ() as *const _,
            };
            let spawn = if found.is_some() { libc::posix_spawn } else { libc::posix_spawnp };
            spawn(
                &mut pid,
                found.as_deref().unwrap_or(self.get_program_cstr()).as_ptr(),
                &actions.0,
                ptr::null(),
                self.get_argv().as_ptr() as *const _,
                envp as *const _,
            )
        })?;
        Ok((Process { pid, status: None }, ours))
    }

    /// Starts the program, waits for it, and ends this program with its status.
    pub fn exec(&mut self, default: Stdio) -> io::Error {
        let result = self.spawn(default, true).and_then(|(mut process, pipes)| {
            // The program keeps its ends of the pipes, and nobody reads or writes these.
            drop(pipes);
            process.wait()
        });
        match result {
            Ok(status) => {
                let code = status.code().or_else(|| status.signal().map(|signal| 128 + signal));
                unsafe { libc::_exit(code.unwrap_or(1)) }
            }
            Err(error) => error,
        }
    }
}

////////////////////////////////////////////////////////////////////////////////
// Processes
////////////////////////////////////////////////////////////////////////////////

pub struct Process {
    pid: pid_t,
    status: Option<ExitStatus>,
}

impl Process {
    pub fn id(&self) -> u32 {
        self.pid as u32
    }

    pub fn kill(&self) -> io::Result<()> {
        self.send_signal(libc::SIGKILL)
    }

    pub fn send_signal(&self, signal: i32) -> io::Result<()> {
        // Another program can have the pid once this one was waited for.
        if self.status.is_some() {
            Ok(())
        } else {
            cvt(unsafe { libc::kill(self.pid, signal) }).map(drop)
        }
    }

    pub fn send_process_group_signal(&self, _signal: i32) -> io::Result<()> {
        Err(io::const_error!(ErrorKind::Unsupported, "classic Mac OS has no process groups"))
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        let mut status = 0 as c_int;
        cvt_r(|| unsafe { libc::waitpid(self.pid, &mut status, 0) })?;
        self.status = Some(ExitStatus(status));
        Ok(ExitStatus(status))
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if let Some(status) = self.status {
            return Ok(Some(status));
        }
        let mut status = 0 as c_int;
        let pid = cvt(unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) })?;
        if pid == 0 {
            return Ok(None);
        }
        self.status = Some(ExitStatus(status));
        Ok(self.status)
    }
}

/// A status as `waitpid` gives it.
#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
pub struct ExitStatus(c_int);

impl ExitStatus {
    pub fn exit_ok(&self) -> Result<(), ExitStatusError> {
        match NonZero::try_from(self.0) {
            Ok(failure) => Err(ExitStatusError(failure)),
            Err(_) => Ok(()),
        }
    }

    pub fn code(&self) -> Option<i32> {
        libc::WIFEXITED(self.0).then(|| libc::WEXITSTATUS(self.0))
    }

    pub fn signal(&self) -> Option<i32> {
        libc::WIFSIGNALED(self.0).then(|| libc::WTERMSIG(self.0))
    }

    pub fn core_dumped(&self) -> bool {
        false
    }

    pub fn stopped_signal(&self) -> Option<i32> {
        None
    }

    pub fn continued(&self) -> bool {
        false
    }

    pub fn into_raw(&self) -> c_int {
        self.0
    }
}

impl From<c_int> for ExitStatus {
    fn from(status: c_int) -> ExitStatus {
        ExitStatus(status)
    }
}

impl fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(code) = self.code() {
            write!(f, "exit status: {code}")
        } else if let Some(signal) = self.signal() {
            write!(f, "signal: {signal}")
        } else {
            write!(f, "unrecognised wait status: {} {:#x}", self.0, self.0)
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub struct ExitStatusError(NonZero<c_int>);

impl Into<ExitStatus> for ExitStatusError {
    fn into(self) -> ExitStatus {
        ExitStatus(self.0.into())
    }
}

impl ExitStatusError {
    pub fn code(self) -> Option<NonZero<i32>> {
        ExitStatus(self.0.into()).code().map(|code| code.try_into().unwrap())
    }
}
