//! Windows subprocess lifetime for shells and approved commands.
#[cfg(windows)]
pub struct ProcessTree(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl ProcessTree {
    pub fn attach(id: u32) -> std::io::Result<Self> {
        use std::{
            io::Error,
            mem::size_of,
            os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        };
        use windows_sys::Win32::System::{JobObjects::*, Threading::*};

        // Both handles are owned by this scope. The session keeps the only
        // job handle so a timeout, cancellation or close also ends descendants.
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return Err(Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(raw);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(Error::last_os_error());
            }
            let raw = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, id);
            if raw.is_null() {
                return Err(Error::last_os_error());
            }
            let process = OwnedHandle::from_raw_handle(raw);
            if AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) == 0 {
                return Err(Error::last_os_error());
            }
            Ok(Self(job))
        }
    }

    pub fn terminate(&self) {
        use std::os::windows::io::AsRawHandle;
        // The job is exclusively owned by this session.
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0.as_raw_handle(), 1);
        }
    }
}
