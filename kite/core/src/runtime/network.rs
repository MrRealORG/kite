// HTTPS for APKs. Every host needs the user's consent through the player, and
// requests are validated before any process sees them: https only, a plain
// host name, a conservative URL alphabet and safe header names and values.
// The system curl runs with fixed arguments and no shell.
use super::R;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
};
pub struct Request {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
const MAX_BODY: usize = 4 << 20;
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.to_ascii_lowercase();
    if host.is_empty() || host.len() > 253 || host.contains('@') || host.contains(':') {
        return None;
    }
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') || host.starts_with('.') || host.starts_with('-') {
        return None;
    }
    // private ranges and localhost are never reachable from an APK
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".localhost") || host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    Some(host)
}
pub fn validate(req: &Request) -> R<String> {
    let host = host_of(&req.url).ok_or("Only https:// URLs to public host names are allowed")?;
    if req.url.len() > 4096 || !req.url.bytes().all(|b| b.is_ascii_graphic() && !b"\"'`\\<>{}|^ ".contains(&b)) {
        return Err("Unsupported characters in URL".into());
    }
    if !matches!(req.method.as_str(), "GET" | "POST" | "PUT" | "DELETE" | "PATCH" | "HEAD") {
        return Err("Unsupported HTTP method".into());
    }
    for (k, v) in &req.headers {
        if k.is_empty() || k.len() > 64 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || v.len() > 2048 || v.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err("Unsupported HTTP header".into());
        }
    }
    if req.body.as_ref().is_some_and(|b| b.len() > MAX_BODY) {
        return Err("Request body too large".into());
    }
    Ok(host)
}
/// `consent` receives "https://host/" and returns whether the user allows it.
pub fn fetch(req: &Request, internet: bool, consent: Option<fn(&str) -> bool>) -> R<Response> {
    let host = validate(req)?;
    if !internet || !consent.is_some_and(|ask| ask(&format!("https://{host}/"))) {
        return Err("Network request blocked".into());
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?).join("System32/curl.exe"));
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-q", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "3", "-L", "--max-time", "20", "--max-filesize", "4194304", "--silent", "--include", "--compressed", "-X", &req.method]);
    for (k, v) in &req.headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    if req.body.is_some() {
        cmd.args(["--data-binary", "@-"]);
    }
    cmd.arg("--").arg(&req.url);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "System curl unavailable")?;
    if let (Some(mut si), Some(b)) = (child.stdin.take(), req.body.as_ref()) {
        let _ = si.write_all(b);
    }
    let mut buf = Vec::new();
    let result = child.stdout.take().unwrap().take((MAX_BODY + 65536) as u64).read_to_end(&mut buf);
    let status = child.wait().map_err(|_| "Network process failed")?;
    if !status.success() || result.is_err() {
        return Err("HTTPS request failed".into());
    }
    parse(&buf)
}
pub fn parse(buf: &[u8]) -> R<Response> {
    // with redirects curl prints several header blocks; keep the last one
    let mut rest = buf;
    loop {
        let end = rest.windows(4).position(|w| w == b"\r\n\r\n").ok_or("Invalid HTTP response")?;
        let head = String::from_utf8_lossy(&rest[..end]).to_string();
        let body = &rest[end + 4..];
        let status: u16 = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("Invalid HTTP status")?;
        if (300..400).contains(&status) || status == 100 {
            if body.starts_with(b"HTTP/") {
                rest = body;
                continue;
            }
        }
        let headers = head.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
        return Ok(Response { status, headers, body: body.to_vec() });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_deny() {
        let r = Request { url: "https://api.github.com/zen".into(), method: "GET".into(), headers: vec![], body: None };
        assert!(fetch(&r, true, None).is_err());
        assert!(fetch(&r, false, Some(|_| true)).is_err());
    }
    #[test]
    fn rejects_unsafe_requests() {
        for u in ["http://example.com/", "https://localhost/", "https://127.0.0.1/", "https://user@host.com/", "https://a.com/\"x", "https://a.com:8080/", "file:///etc/passwd", "https://a.com/ space"] {
            let r = Request { url: u.into(), method: "GET".into(), headers: vec![], body: None };
            assert!(validate(&r).is_err(), "{u}");
        }
        let r = Request { url: "https://api.example.org/v1?q=1".into(), method: "GET".into(), headers: vec![("X-Bad".into(), "a\r\nb".into())], body: None };
        assert!(validate(&r).is_err());
        let ok = Request { url: "https://api.example.org/v1?q=1&x=%20".into(), method: "POST".into(), headers: vec![("Content-Type".into(), "application/json".into())], body: Some(b"{}".to_vec()) };
        assert_eq!(validate(&ok).unwrap(), "api.example.org");
    }
    #[test]
    fn parses_redirect_chain() {
        let raw = b"HTTP/1.1 301 Moved\r\nLocation: x\r\n\r\nHTTP/2 200\r\ncontent-type: text/plain\r\n\r\nhello";
        let r = parse(raw).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"hello");
        assert_eq!(r.headers[0].0, "content-type");
    }
}
