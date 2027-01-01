//! A Windows job keeps the game's children together after a launcher exits.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

use crate::launch::Command;
use crate::output::Output;

#[derive(Debug, Clone)]
pub struct Handle(Arc<OwnedHandle>);

#[derive(Debug, Clone, PartialEq)]
pub struct Exit {
    pub code: Option<i32>,
    pub seconds: u32,
    /// The end of what it wrote.
    pub output: String,
}

pub fn start(
    command: &Command,
    follow: bool,
) -> std::io::Result<(Handle, impl Future<Output = Exit> + Send + 'static + use<>)> {
    // An unnamed job with the caller's default security descriptor.
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let job = Handle(Arc::new(unsafe { OwnedHandle::from_raw_handle(raw) }));
    let mut child = tokio::process::Command::new(&command.program)
        .args(&command.arguments)
        .current_dir(&command.directory)
        .envs(command.environment.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let process = child
        .raw_handle()
        .ok_or_else(|| std::io::Error::other("Missing game handle"))?;
    // Both handles remain owned for the duration of the call.
    if unsafe { AssignProcessToJobObject(raw, process) } == 0 {
        let error = std::io::Error::last_os_error();
        let _ = child.start_kill();
        return Err(error);
    }
    let output = Output::of(&mut child);
    let started = Instant::now();
    let watched = job.clone();
    Ok((job, async move {
        let code = child.wait().await.ok().and_then(|s| s.code());
        while follow && code == Some(0) && !watched.processes().is_empty() {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let played = started.elapsed();
        Exit {
            code,
            seconds: played.as_secs().min(i32::MAX as u64) as u32,
            output: output.end().await,
        }
    }))
}

impl Handle {
    pub fn processes(&self) -> Vec<u32> {
        // JOBOBJECT_BASIC_PROCESS_ID_LIST starts with two DWORDs followed
        // by a variable number of pointer-sized process IDs.
        let mut list = vec![0usize; 32];
        loop {
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    list.as_mut_ptr().cast(),
                    std::mem::size_of_val(&list[..]) as u32,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 {
                let header = list.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
                let count = unsafe { (*header).NumberOfProcessIdsInList } as usize;
                return list
                    .iter()
                    .skip(8 / size_of::<usize>())
                    .take(count)
                    .map(|id| *id as u32)
                    .collect();
            }
            if std::io::Error::last_os_error().raw_os_error() != Some(234) || list.len() >= 65536 {
                return vec![];
            }
            list.resize(list.len() * 2, 0);
        }
    }

    pub fn stop(&self, force: bool) {
        if force {
            unsafe {
                TerminateJobObject(self.0.as_raw_handle(), 1);
            }
            return;
        }
        unsafe extern "system" fn close(window: HWND, data: LPARAM) -> i32 {
            // EnumWindows calls synchronously while pids is alive.
            let pids = unsafe { &*(data as *const Vec<u32>) };
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(window, &mut pid);
            }
            if pids.contains(&pid) {
                unsafe {
                    PostMessageW(window, WM_CLOSE, 0, 0);
                }
            }
            1
        }
        let pids = self.processes();
        unsafe {
            EnumWindows(Some(close), (&pids as *const Vec<u32>) as LPARAM);
        }
    }
}

pub(crate) fn process(pid: u32) -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    (!handle.is_null())
        .then(|| unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) })
}
