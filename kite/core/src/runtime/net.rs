//! java.net.URL and HttpURLConnection over the consent-gated HTTPS client.
//! Every host needs the user's approval; denied requests raise IOException.
use super::droid::*;
use super::jlib::*;
use super::network;
use super::vm::{Ref, Vm, VR};

fn conn_send(vm: &mut Vm, c: Ref) -> VR<()> {
    if vm.xget(c, "done") != 0 {
        return Ok(());
    }
    vm.xset(c, "done", 1);
    let url = vm.st(vm.xget(c, "url") as Ref);
    let method = {
        let m = vm.xget(c, "method") as Ref;
        if m == 0 { "GET".to_string() } else { vm.st(m) }
    };
    let headers: Vec<(String, String)> = {
        let h = vm.xget(c, "hdrs") as Ref;
        if h == 0 {
            vec![]
        } else {
            let items = map_items(vm, h)?;
            items.into_iter().map(|(k, v)| (vm.st(k), vm.st(v))).collect()
        }
    };
    let body = {
        let o = vm.xget(c, "out") as Ref;
        if o == 0 {
            None
        } else {
            vm.host::<super::jlib2::OutStream>(o).map(|s| s.data.clone())
        }
    };
    let internet = st(vm).internet;
    let consent = st(vm).consent;
    let req = network::Request { url: url.clone(), method, headers, body };
    match network::fetch(&req, internet, consent) {
        Ok(resp) => {
            vm.xset(c, "code", resp.status as u64);
            let b = vm.byte_array(&resp.body)?;
            vm.xset(c, "body", b as u64);
            let m = vm.alloc("Ljava/util/HashMap;")?;
            for (k, v) in resp.headers {
                let kr = vm.str(&k)?;
                let vr = vm.str(&v)?;
                let l = vm.alloc("Ljava/util/ArrayList;")?;
                list(vm, l)?.push(vr);
                map_put(vm, m, kr, l)?;
            }
            vm.xset(c, "rh", m as u64);
            Ok(())
        }
        Err(e) => {
            vm.xset(c, "done", 0);
            toast(vm, &e);
            Err(vm.throw(if e.contains("blocked") { "Ljava/io/IOException;" } else { "Ljava/net/UnknownHostException;" }, &e))
        }
    }
}
fn body_stream(vm: &mut Vm, c: Ref) -> VR<Ref> {
    conn_send(vm, c)?;
    let code = vm.xget(c, "code");
    if code >= 400 {
        return Err(vm.throw("Ljava/io/FileNotFoundException;", &format!("HTTP {code}")));
    }
    let b = vm.xget(c, "body") as Ref;
    let data = bytes_of(vm, b)?;
    super::jlib2::in_stream(vm, "Ljava/io/ByteArrayInputStream;", data)
}
pub fn register(vm: &mut Vm) {
    vm.reg("Ljava/net/URL;", &[
        ("<init>(Ljava/lang/String;)", h!(vm, a, {
            let s = sarg(vm, a[1])?;
            if !s.contains("://") { return Err(vm.throw("Ljava/net/MalformedURLException;", &format!("no protocol: {s}"))) }
            vm.xset(a[0], "s", a[1] as u64); 0
        })),
        ("<init>(Ljava/net/URL;Ljava/lang/String;)", h!(vm, a, { let base = vm.st(vm.xget(a[1], "s") as Ref); let rel = sarg(vm, a[2])?; let full = if rel.contains("://") { rel.to_string() } else if rel.starts_with('/') { let origin: String = base.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"); format!("{origin}{rel}") } else { format!("{}/{rel}", base.rsplit_once('/').map(|x| x.0).unwrap_or(&base)) }; let r = vm.str(&full)?; vm.xset(a[0], "s", r as u64); 0 })),
        ("openConnection", h!(vm, a, { let c = vm.alloc("Ljavax/net/ssl/HttpsURLConnection;")?; let s = vm.xget(a[0], "s"); vm.xset(c, "url", s); c as u64 })),
        ("openStream", h!(vm, a, { let c = vm.alloc("Ljavax/net/ssl/HttpsURLConnection;")?; let s = vm.xget(a[0], "s"); vm.xset(c, "url", s); body_stream(vm, c)? as u64 })),
        ("toString", h!(vm, a, vm.xget(a[0], "s"))),
        ("toExternalForm", h!(vm, a, vm.xget(a[0], "s"))),
        ("getHost", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let h = s.split("://").nth(1).and_then(|x| x.split(['/', ':', '?']).next()).unwrap_or("").to_string(); vm.str(&h)? as u64 })),
        ("getProtocol", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let p = s.split(':').next().unwrap_or("").to_string(); vm.str(&p)? as u64 })),
        ("getPath", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let p = s.split("://").nth(1).and_then(|x| x.find('/').map(|i| x[i..].split('?').next().unwrap_or("").to_string())).unwrap_or_default(); vm.str(&p)? as u64 })),
        ("getQuery", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); match s.split_once('?') { Some((_, q)) => vm.str(q)? as u64, None => 0 } })),
        ("getPort", h!(vm, a, (-1i32) as u32 as u64)),
        ("toURI", h!(vm, a, a[0] as u64)),
    ]);
    for cls in ["Ljava/net/HttpURLConnection;", "Ljavax/net/ssl/HttpsURLConnection;", "Ljava/net/URLConnection;"] {
        vm.reg(cls, &[
            ("setRequestMethod", h!(vm, a, { vm.xset(a[0], "method", a[1] as u64); 0 })),
            ("getRequestMethod", h!(vm, a, { let m = vm.xget(a[0], "method"); if m != 0 { m } else { vm.intern("GET")? as u64 } })),
            ("setRequestProperty", h!(vm, a, { let mut h = vm.xget(a[0], "hdrs") as Ref; if h == 0 { h = vm.alloc("Ljava/util/LinkedHashMap;")?; vm.xset(a[0], "hdrs", h as u64); } map_put(vm, h, a[1], a[2])?; 0 })),
            ("addRequestProperty", h!(vm, a, { let mut h = vm.xget(a[0], "hdrs") as Ref; if h == 0 { h = vm.alloc("Ljava/util/LinkedHashMap;")?; vm.xset(a[0], "hdrs", h as u64); } map_put(vm, h, a[1], a[2])?; 0 })),
            ("setDoOutput", h!(vm, a, { if a[1] != 0 && vm.xget(a[0], "method") == 0 { let p = vm.intern("POST")?; vm.xset(a[0], "method", p as u64); } 0 })),
            ("setDoInput", h!(vm, a, 0)),
            ("setUseCaches", h!(vm, a, 0)),
            ("setConnectTimeout", h!(vm, a, 0)),
            ("setReadTimeout", h!(vm, a, 0)),
            ("setInstanceFollowRedirects", h!(vm, a, 0)),
            ("setChunkedStreamingMode", h!(vm, a, 0)),
            ("setFixedLengthStreamingMode", h!(vm, a, 0)),
            ("setSSLSocketFactory", h!(vm, a, 0)),
            ("setHostnameVerifier", h!(vm, a, 0)),
            ("connect", h!(vm, a, { conn_send(vm, a[0])?; 0 })),
            ("disconnect", h!(vm, a, 0)),
            ("getOutputStream", h!(vm, a, { let o = vm.xget(a[0], "out") as Ref; if o != 0 { o as u64 } else { let r = vm.alloc("Ljava/io/ByteArrayOutputStream;")?; vm.vcall(r, "<init>", "()V", &[])?; vm.xset(a[0], "out", r as u64); r as u64 } })),
            ("getInputStream", h!(vm, a, body_stream(vm, a[0])? as u64)),
            ("getErrorStream", h!(vm, a, { conn_send(vm, a[0])?; if vm.xget(a[0], "code") >= 400 { let b = vm.xget(a[0], "body") as Ref; let d = bytes_of(vm, b)?; super::jlib2::in_stream(vm, "Ljava/io/ByteArrayInputStream;", d)? as u64 } else { 0 } })),
            ("getResponseCode", h!(vm, a, { conn_send(vm, a[0])?; vm.xget(a[0], "code") })),
            ("getResponseMessage", h!(vm, a, { conn_send(vm, a[0])?; let c = vm.xget(a[0], "code"); vm.str(if c < 300 { "OK" } else { "Error" })? as u64 })),
            ("getContentLength", h!(vm, a, { conn_send(vm, a[0])?; let b = vm.xget(a[0], "body") as Ref; vm.arr(b).map(|x| x.len()).unwrap_or(0) as u64 })),
            ("getContentType", h!(vm, a, { conn_send(vm, a[0])?; let m = vm.xget(a[0], "rh") as Ref; let k = vm.str("content-type")?; match map_find(vm, m, k)? { Some(i) => { let l = jmap(vm, m)?.entries[i].unwrap().1; list(vm, l)?.first().copied().unwrap_or(0) as u64 } None => 0 } })),
            ("getHeaderField(Ljava/lang/String;)", h!(vm, a, { conn_send(vm, a[0])?; let m = vm.xget(a[0], "rh") as Ref; let k = sarg(vm, a[1])?.to_lowercase(); let k = vm.str(&k)?; match map_find(vm, m, k)? { Some(i) => { let l = jmap(vm, m)?.entries[i].unwrap().1; list(vm, l)?.first().copied().unwrap_or(0) as u64 } None => 0 } })),
            ("getHeaderFields", h!(vm, a, { conn_send(vm, a[0])?; vm.xget(a[0], "rh") })),
            ("getURL", h!(vm, a, { let r = vm.alloc("Ljava/net/URL;")?; let s = vm.xget(a[0], "url"); vm.xset(r, "s", s); r as u64 })),
            ("usingProxy", h!(vm, a, 0)),
        ]);
    }
    vm.reg("Ljava/net/URLEncoder;", &[("encode", h!(vm, a, { let s = sarg(vm, a[0])?; let mut o = String::new(); for b in s.bytes() { if b.is_ascii_alphanumeric() || b"-_.*".contains(&b) { o.push(b as char) } else if b == b' ' { o.push('+') } else { o += &format!("%{b:02X}") } } vm.str(&o)? as u64 }))]);
    vm.reg("Ljava/net/URLDecoder;", &[("decode", h!(vm, a, { let s = sarg(vm, a[0])?; let b = s.as_bytes(); let mut out = vec![]; let mut i = 0; while i < b.len() { if b[i] == b'%' && i + 2 < b.len() { if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue } } out.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1 } vm.str(&String::from_utf8_lossy(&out))? as u64 }))]);
    vm.reg("Ljava/net/InetAddress;", &[("getByName", h!(vm, a, { let h = sarg(vm, a[0])?; return Err(vm.throw("Ljava/net/UnknownHostException;", &h)) }))]);
    vm.reg("Ljava/net/Socket;", &[("<init>", h!(vm, a, return Err(vm.throw("Ljava/net/SocketException;", "Raw sockets are not available in KITE"))))]);
}
