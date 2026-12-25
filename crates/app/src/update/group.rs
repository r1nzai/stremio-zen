//! A command and everything it starts, as one: it shows no window, leaves the processor to what
//! the user is doing, and ends as a whole. On Windows it ends with this app too, however that ends.

use std::{
    io,
    process::{Child, Command},
};

pub use system::Group;

/// Starts `command` with a group of its own.
pub fn start(command: &mut Command) -> io::Result<(Child, Group)> {
    system::start(command)
}

/// Keeps `command` from opening a console.
pub fn hide(command: &mut Command) {
    system::hide(command);
}

#[cfg(windows)]
mod system {
    use std::{
        io,
        os::windows::{
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::CommandExt,
        },
        process::{Child, Command},
    };

    use windows::Win32::{
        Foundation::HANDLE,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject, TerminateJobObject,
            },
            Threading::{
                BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread,
                ResumeThread, THREAD_SUSPEND_RESUME,
            },
        },
    };

    /// A job, which Windows ends when its last handle closes: this one.
    pub struct Group(OwnedHandle);

    impl Group {
        fn new() -> io::Result<Self> {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the handle is new and this one's own, and the limits outlive the call.
            unsafe {
                let job = CreateJobObjectW(None, None)?;
                let group = Self(OwnedHandle::from_raw_handle(job.0));
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                )?;
                Ok(group)
            }
        }

        pub fn end(&self) {
            // SAFETY: the job is open for as long as `self` is.
            let _ = unsafe { TerminateJobObject(HANDLE(self.0.as_raw_handle()), 1) };
        }
    }

    pub fn hide(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW.0);
    }

    pub fn start(command: &mut Command) -> io::Result<(Child, Group)> {
        let group = Group::new()?;
        // It waits until it's in the job: what it started before that would be outside.
        let flags = CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS | CREATE_SUSPENDED;
        let mut child = command.creation_flags(flags.0).spawn()?;
        // SAFETY: both handles are open.
        let joined = unsafe {
            AssignProcessToJobObject(
                HANDLE(group.0.as_raw_handle()),
                HANDLE(child.as_raw_handle()),
            )
        };
        if let Err(error) = joined
            .map_err(io::Error::from)
            .and_then(|()| resume(child.id()))
        {
            let _ = child.kill();
            return Err(error);
        }
        Ok((child, group))
    }

    /// Lets the one thread of a process that was started suspended go. Rust doesn't hand out the
    /// thread it got from Windows.
    fn resume(process: u32) -> io::Result<()> {
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        // SAFETY: the snapshot and the thread are this function's own, and closed with it.
        unsafe {
            let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?;
            let _closes = OwnedHandle::from_raw_handle(all.0);
            let mut next = Thread32First(all, &mut entry);
            while next.is_ok() {
                if entry.th32OwnerProcessID == process {
                    let thread = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)?;
                    let _closes = OwnedHandle::from_raw_handle(thread.0);
                    if ResumeThread(thread) == u32::MAX {
                        return Err(io::Error::last_os_error());
                    }
                    return Ok(());
                }
                next = Thread32Next(all, &mut entry);
            }
        }
        Err(io::Error::other("its thread wasn't found"))
    }
}

#[cfg(unix)]
mod system {
    use std::{
        io,
        os::unix::process::CommandExt,
        process::{Child, Command},
    };

    pub struct Group(i32);

    impl Group {
        pub fn end(&self) {
            // SAFETY: a plain call; a group that's gone is an error it gives back.
            unsafe { libc::killpg(self.0, libc::SIGKILL) };
        }
    }

    pub fn hide(_: &mut Command) {}

    pub fn start(command: &mut Command) -> io::Result<(Child, Group)> {
        let child = command.process_group(0).spawn()?;
        let group = Group(child.id() as i32);
        // SAFETY: a plain call on a process that hasn't been waited for.
        unsafe { libc::setpriority(libc::PRIO_PGRP, child.id(), 10) };
        Ok((child, group))
    }
}
