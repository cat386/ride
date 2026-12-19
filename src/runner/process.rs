use std::io;
use std::process::{Child, Command, Stdio};

/// Группа процессов, которую можно остановить даже после выхода родителя.
pub(crate) struct ProcessTree {
    #[cfg(windows)]
    job: Option<windows::Job>,
}

impl ProcessTree {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let child = command.spawn()?;
        let tree = Self {
            #[cfg(windows)]
            job: windows::Job::attach(&child),
        };
        Ok((child, tree))
    }

    pub(crate) fn terminate(&self, child: &mut Child) -> io::Result<()> {
        #[cfg(windows)]
        if self.job.as_ref().is_some_and(windows::Job::terminate) {
            return Ok(());
        }
        #[cfg(windows)]
        if child.try_wait()?.is_none() {
            use std::os::windows::process::CommandExt;
            if let Some(root) = std::env::var_os("SystemRoot") {
                let program = std::path::PathBuf::from(root).join("System32/taskkill.exe");
                if Command::new(program)
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .creation_flags(0x08000000) // CREATE_NO_WINDOW
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
                {
                    return Ok(());
                }
            }
        }
        #[cfg(unix)]
        if Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            Ok(())
        } else {
            child.kill()
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::process::Child;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const std::ffi::c_void, name: *const u16) -> RawHandle;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
    }

    pub(super) struct Job(OwnedHandle);

    impl Job {
        pub(super) fn attach(child: &Child) -> Option<Self> {
            // Безымянный Job Object с настройками по умолчанию. Его дескриптор
            // принадлежит только родителю и остаётся действительным после выхода cargo.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = OwnedHandle::from_raw_handle(handle);
                (AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0).then_some(Self(job))
            }
        }

        pub(super) fn terminate(&self) -> bool {
            // Дескриптор остаётся открытым на всё время вызова.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) != 0 }
        }
    }
}
