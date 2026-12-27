use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;

use crate::core::logging;

pub fn open_target(target: &str) {
    if let Err(error) = open::that_detached(target) {
        logging::error(format!("Cannot open {target}: {error}"));
    }
}

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0
    }
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        // SAFETY: geteuid takes no arguments and has no preconditions.
        unsafe { geteuid() == 0 }
    }
}

pub fn command_exists(name: &str) -> bool {
    which::which(name).is_ok()
}

pub fn run_elevated_ps(ps_command: &str, iface: &str, timeout: u64) -> Result<bool, String> {
    const UAC_CANCELLED_EXIT_CODE: i32 = 1223;
    let utf16: Vec<u8> = ps_command
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    let template = "$ErrorActionPreference = 'Stop'; try { $p = Start-Process powershell -Verb runAs -ArgumentList '-NoProfile -NonInteractive -EncodedCommand %CMD%' -Wait -PassThru; exit $p.ExitCode } catch [System.OperationCanceledException] { exit 1223 } catch { exit 1 }";
    let launcher = template.replace("%CMD%", &encoded);
    let (code, output) = run_command(
        &[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &launcher,
        ],
        timeout,
    );
    if code == 0 {
        return Ok(true);
    }
    if code == UAC_CANCELLED_EXIT_CODE {
        return Err("UAC elevation cancelled by user".into());
    }
    logging::error(format!(
        "Elevated PowerShell command failed on {iface} (code={code}): {}",
        output.trim()
    ));
    Ok(false)
}

pub fn run_command(cmd: &[&str], timeout_secs: u64) -> (i32, String) {
    let Some((program, args)) = cmd.split_first() else {
        return (-1, "empty command".into());
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // Keep CLI output in the GUI process.
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return (-1, error.to_string()),
    };
    // Drain both pipes while the child runs. Waiting first can block a large response.
    fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    }
    let stdout = drain(child.stdout.take().unwrap());
    let stderr = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut output = stdout.join().unwrap_or_default();
                output.extend(stderr.join().unwrap_or_default());
                return (
                    status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&output).into_owned(),
                );
            }
            Ok(None) if start.elapsed() < Duration::from_secs(timeout_secs) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return (
                    -1,
                    result
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "command timed out".into()),
                );
            }
        }
    }
}
