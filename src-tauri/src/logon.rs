//! Windows에 로그인할 때 자동 실행. Run 키에 적으면 다른 시작 프로그램이 하나씩 켜지기를 기다려 1~2분 늦어지므로
//! 작업 스케줄러의 로그인 작업을 쓰고, 막힌 PC에서만 Run 키를 쓴다. 설치 창도 이 파일을 함께 쓴다.
use std::path::Path;
use windows::core::{Result, BSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows_registry::CURRENT_USER;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "RenewDesk";

/// 작업 폴더, 이 사용자의 작업 이름, `도메인\사용자`. 이름은 PC 전체가 함께 쓰므로 사용자마다 다르게 한다.
fn tasks() -> Result<(ITaskFolder, BSTR, String)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        let (domain, user) = (service.ConnectedDomain()?, service.ConnectedUser()?);
        Ok((service.GetFolder(&BSTR::from("\\"))?, BSTR::from(format!("{NAME} ({user})")), format!("{domain}\\{user}")))
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// 배터리로 켜도 실행하고, 오래 켜 두어도 끝내지 않는다. 우선순위를 적지 않으면 보통보다 낮게 실행된다.
fn definition(exe: &Path, user: &str) -> String {
    let (exe, user) = (escape(&exe.display().to_string()), escape(user));
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><LogonTrigger><UserId>{user}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="A"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority></Settings>
<Actions Context="A"><Exec><Command>{exe}</Command></Exec></Actions>
</Task>"#
    )
}

fn add_task(exe: &Path) -> Result<()> {
    let (folder, name, user) = tasks()?;
    let none = VARIANT::default();
    let xml = BSTR::from(definition(exe, &user));
    unsafe { folder.RegisterTask(&name, &xml, TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)? };
    Ok(())
}

fn task() -> Result<IRegisteredTask> {
    let (folder, name, _) = tasks()?;
    unsafe { folder.GetTask(&name) }
}

/// Run 키에 있고, 작업 관리자의 시작 앱에서 끄지 않았는지
fn in_run_key() -> bool {
    let off = CURRENT_USER.open(APPROVED_KEY).and_then(|k| k.get_value(NAME)).is_ok_and(|v| v.first().is_some_and(|b| b & 1 == 1));
    !off && CURRENT_USER.open(RUN_KEY).and_then(|k| k.get_string(NAME)).is_ok()
}

fn leave_run_key() -> std::result::Result<(), String> {
    match CURRENT_USER.create(RUN_KEY) {
        Ok(key) if key.get_string(NAME).is_ok() => key.remove_value(NAME).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

pub fn enabled() -> bool {
    task().and_then(|t| unsafe { t.Enabled() }).is_ok_and(|on| on.as_bool()) || in_run_key()
}

pub fn set(on: bool, exe: &Path) -> std::result::Result<(), String> {
    if on {
        if add_task(exe).is_ok() {
            return leave_run_key();
        }
        let key = CURRENT_USER.create(RUN_KEY).map_err(|e| e.to_string())?;
        return key.set_string(NAME, format!("\"{}\"", exe.display())).map_err(|e| e.to_string());
    }
    if task().is_ok() {
        tasks().and_then(|(folder, name, _)| unsafe { folder.DeleteTask(&name, 0) }).map_err(|e| e.message())?;
    }
    leave_run_key()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_escaped() {
        let xml = definition(Path::new(r"C:\a & b\renewdesk.exe"), r"PC\나<1>");
        assert!(xml.contains(r"<Command>C:\a &amp; b\renewdesk.exe</Command>"));
        assert_eq!(xml.matches(r"<UserId>PC\나&lt;1&gt;</UserId>").count(), 2);
    }
    /// 이 PC의 작업 스케줄러가 정의를 받아들이는지. 진짜 작업은 건드리지 않는다.
    #[test]
    #[ignore]
    fn real_task_is_accepted() {
        let (folder, _, user) = tasks().unwrap();
        let (name, none) = (BSTR::from("RenewDesk test"), VARIANT::default());
        let xml = BSTR::from(definition(Path::new(r"C:\Windows\System32\whoami.exe"), &user));
        unsafe {
            let task = folder.RegisterTask(&name, &xml, TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none).unwrap();
            let settings = task.Definition().unwrap().Settings().unwrap();
            let mut priority = 0;
            settings.Priority(&mut priority).unwrap();
            let on = task.Enabled().unwrap().as_bool();
            folder.DeleteTask(&name, 0).unwrap();
            assert!(on && priority == 4);
        }
    }
}
