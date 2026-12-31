//! Starting a scheduled task straight through the scheduler's own interface: `schtasks /run` is a program that has to be
//! loaded first, 50 to 70 ms of waiting for the user.
use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::{
    Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
    TaskScheduler::{ITaskService, TaskScheduler},
};
use windows::core::BSTR;

/// Starts the task `name` of the root folder; false when there is none or it may not be started.
pub fn run(name: &str) -> bool { start(name, false) }

/// The same for a task that somebody may have switched off: it is switched on again first, which takes an administrator.
pub fn revive(name: &str) -> bool { start(name, true) }

fn start(name: &str, enable: bool) -> bool {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let started = || -> windows::core::Result<()> {
            let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            s.Connect(&Default::default(), &Default::default(), &Default::default(), &Default::default())?;
            let task = s.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(name))?;
            if enable && task.Enabled()? == VARIANT_FALSE { task.SetEnabled(VARIANT_TRUE)?; }
            task.Run(&Default::default())?;
            Ok(())
        };
        let ok = started().is_ok();
        if com { CoUninitialize(); }
        ok
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_task_that_does_not_exist_is_not_started() {
        assert!(!super::run("winrust-no-such-task") && !super::revive("winrust-no-such-task"));
    }
}
