use std::io::Write;
use std::process::{Command, Stdio};

use super::Notifier;
use crate::process::hide_console;

/// Rings the terminal bell (Windows Terminal flashes the taskbar entry) and shows
/// a desktop toast: through PowerShell's WinRT access on Windows, `notify-send`
/// elsewhere. Both run detached and failures are only logged.
#[derive(Debug, Clone, Copy, Default)]
pub struct DesktopNotifier;

impl Notifier for DesktopNotifier {
    fn notify(&self, title: &str, body: &str) {
        let mut out = std::io::stdout();
        let _ = out.write_all(b"\x07").and_then(|()| out.flush());
        if let Err(e) = toast(title, body) {
            tracing::debug!("toast failed: {e}");
        }
    }
}

#[cfg(windows)]
fn toast(title: &str, body: &str) -> std::io::Result<()> {
    // PowerShell's own AppUserModelID is registered on every Windows install, so
    // the toast needs no shortcut or registration of our own.
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue';\
         [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null;\
         $t = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
         $x = $t.GetElementsByTagName('text');\
         $x.Item(0).AppendChild($t.CreateTextNode('{}')) > $null;\
         $x.Item(1).AppendChild($t.CreateTextNode('{}')) > $null;\
         $n = [Windows.UI.Notifications.ToastNotification]::new($t);\
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($n)",
        ps_quote(title),
        ps_quote(body)
    );
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    spawn_detached(command)
}

#[cfg(not(windows))]
fn toast(title: &str, body: &str) -> std::io::Result<()> {
    let mut command = Command::new("notify-send");
    command.args([title, body]);
    spawn_detached(command)
}

fn spawn_detached(mut command: Command) -> std::io::Result<()> {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_console(&mut command);
    command.spawn().map(drop)
}

/// Escapes text for a single-quoted PowerShell string.
#[cfg(windows)]
fn ps_quote(text: &str) -> String {
    text.replace('\'', "''").replace(['\r', '\n'], " ")
}
