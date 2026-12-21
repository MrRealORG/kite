// A single fixed GET. Never pass guest strings to a process, DNS or the shell.
use super::R;
use std::{
    io::Read,
    process::{Command, Stdio},
};
const ZEN: &str = "https://api.github.com/zen";
pub fn read(url: &str, internet: bool, consent: Option<fn(&str) -> bool>) -> R<String> {
    if !internet || url != ZEN || !consent.is_some_and(|ask| ask(ZEN)) {
        return Err("Network request blocked".into());
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(
            std::path::PathBuf::from(
                std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?,
            )
            .join("System32/curl.exe"),
        );
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    let mut child = cmd
        .args([
            "-q",
            "--proto",
            "=https",
            "--max-time",
            "10",
            "--max-filesize",
            "4096",
            "--fail",
            "--silent",
            "--write-out",
            "\n%{http_code}",
            ZEN,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "System curl unavailable")?;
    let mut buf = Vec::new();
    let result = child
        .stdout
        .take()
        .unwrap()
        .take(4101)
        .read_to_end(&mut buf);
    let status = child.wait().map_err(|_| "Network process failed")?;
    if !status.success() || result.is_err() || buf.len() > 4100 || !buf.ends_with(b"\n200") {
        return Err("HTTPS request failed".into());
    }
    String::from_utf8(buf[..buf.len() - 4].to_vec()).map_err(|_| "Invalid response".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_deny() {
        assert!(read(ZEN, true, None).is_err());
        assert!(read(ZEN, false, Some(|_| panic!())).is_err());
        assert!(read(
            "https://api.github.com/zen?data=1",
            true,
            Some(|_| panic!())
        )
        .is_err());
        assert!(read(ZEN, true, Some(|_| false)).is_err());
    }
}
