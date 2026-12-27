use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::Value;
use url::Url;

use crate::core::constants::{
    GEOHIDE_DNS_DOT_HOST, GEOHIDE_DNS_PRIMARY_IPV4, GEOHIDE_DNS_SECONDARY_IPV4,
    GEOHIDE_DNS_TERTIARY_IPV4, XBOX_DNS_DOT_HOST, XBOX_DNS_PRIMARY_IPV4, XBOX_DNS_SECONDARY_IPV4,
};
use crate::core::logging;
use crate::core::settings::{get_bool, get_setting};

pub const USER_AGENT: &str = "GoidaUnlocker/1.0";
pub const DOH_ENABLED_SETTING: &str = "doh_enabled";
pub const DOH_PROVIDER_SETTING: &str = "doh_provider";
pub const DOH_DEFAULT_PROVIDER: &str = "auto";
pub const DOH_RESOLVER_OPTIONS: [&str; 5] =
    ["auto", "cloudflare", "google", "xbox-dns", "geohide-dns"];
const DOH_AUTO_PROVIDERS: [&str; 2] = ["cloudflare", "google"];
const DOH_STEP_TIMEOUT_CAP: u64 = 5;
const POSITIVE_DNS_TTL: u64 = 300;
const NEGATIVE_DNS_TTL: u64 = 60;
const MAX_REDIRECTS: usize = 3;
pub const MAX_API_BODY: usize = 64 * 1024;
pub const MAX_HOSTS_BODY: usize = 5 * 1024 * 1024;
const MAX_ANSWERS: usize = 100;

type TimedCache<T> = Mutex<HashMap<String, (Instant, T)>>;
static DNS_CACHE: OnceLock<TimedCache<Option<String>>> = OnceLock::new();
static HTTP_CACHE: OnceLock<TimedCache<String>> = OnceLock::new();

fn dns_cache() -> &'static TimedCache<Option<String>> {
    DNS_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn http_cache() -> &'static TimedCache<String> {
    HTTP_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tls_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            // This build uses the ring backend on all supported architectures.
            #[allow(deprecated)]
            let provider = rustls::crypto::ring::default_provider();
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let config = ClientConfig::builder_with_provider(Arc::new(provider))
                .with_safe_default_protocol_versions()
                .expect("TLS protocol configuration")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

fn doh_enabled() -> bool {
    get_bool(DOH_ENABLED_SETTING, true)
}

fn doh_provider() -> String {
    match get_setting(DOH_PROVIDER_SETTING) {
        Some(Value::String(s)) => s,
        _ => DOH_DEFAULT_PROVIDER.to_string(),
    }
}

type Resolver = (&'static str, u16, Option<&'static str>);

fn auto_resolvers() -> Vec<Resolver> {
    DOH_AUTO_PROVIDERS
        .iter()
        .flat_map(|name| resolvers_for(name))
        .collect()
}

fn resolvers_for(provider: &str) -> Vec<Resolver> {
    match provider {
        "cloudflare" => vec![("1.1.1.1", 443, None)],
        "google" => vec![("8.8.8.8", 443, None)],
        "xbox-dns" => vec![
            (XBOX_DNS_PRIMARY_IPV4, 443, Some(XBOX_DNS_DOT_HOST)),
            (XBOX_DNS_SECONDARY_IPV4, 443, Some(XBOX_DNS_DOT_HOST)),
        ],
        "geohide-dns" => vec![
            (GEOHIDE_DNS_PRIMARY_IPV4, 444, Some(GEOHIDE_DNS_DOT_HOST)),
            (GEOHIDE_DNS_SECONDARY_IPV4, 444, Some(GEOHIDE_DNS_DOT_HOST)),
            (GEOHIDE_DNS_TERTIARY_IPV4, 444, Some(GEOHIDE_DNS_DOT_HOST)),
        ],
        _ => Vec::new(),
    }
}

fn doh_resolvers() -> Vec<Resolver> {
    let provider = doh_provider();
    if provider == DOH_DEFAULT_PROVIDER {
        return auto_resolvers();
    }
    let list = resolvers_for(&provider);
    if list.is_empty() {
        logging::warn(format!(
            "Unknown DoH resolver {provider:?} in settings, falling back to {DOH_DEFAULT_PROVIDER}"
        ));
        return auto_resolvers();
    }
    list
}

fn encode_dns_query(hostname: &str) -> Result<(u16, Vec<u8>), String> {
    let mut wire_name = Vec::new();
    for label in hostname.trim_matches('.').split('.') {
        if label.is_empty() {
            continue;
        }
        let raw = if label.is_ascii() {
            label.as_bytes().to_vec()
        } else {
            let ascii = idna::domain_to_ascii(label)
                .map_err(|e| format!("invalid hostname label {label:?}: {e}"))?;
            ascii.into_bytes()
        };
        if raw.len() > 63 {
            return Err(format!("hostname label too long: {label:?}"));
        }
        wire_name.push(raw.len() as u8);
        wire_name.extend_from_slice(&raw);
    }
    if wire_name.is_empty() || wire_name.len() + 1 > 253 {
        return Err(format!("invalid hostname: {hostname:?}"));
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let query_id = ((nanos as u64) ^ ((std::process::id() as u64) << 16)) as u16;
    let mut packet = Vec::with_capacity(12 + wire_name.len() + 5);
    packet.extend_from_slice(&query_id.to_be_bytes());
    packet.extend_from_slice(&0x0100u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&wire_name);
    packet.push(0);
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    Ok((query_id, packet))
}

fn read_dns_name(payload: &[u8], offset: usize) -> Option<(String, usize, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut jumps = 0;
    let mut after_name: Option<usize> = None;
    let mut i = offset;
    loop {
        if i >= payload.len() {
            return None;
        }
        let length = payload[i];
        if length == 0 {
            let joined = labels.join(".").to_lowercase();
            let next = after_name.unwrap_or(i + 1);
            return Some((joined, next, i + 1));
        }
        if length & 0xC0 == 0xC0 {
            if i + 1 >= payload.len() {
                return None;
            }
            if after_name.is_none() {
                after_name = Some(i + 2);
            }
            jumps += 1;
            if jumps > 16 {
                return None;
            }
            i = (((payload[i] as usize) << 8) | payload[i + 1] as usize) & 0x3FFF;
            continue;
        }
        if length & 0xC0 != 0 || i + 1 + length as usize > payload.len() {
            return None;
        }
        let start = i + 1;
        let end = start + length as usize;
        labels.push(String::from_utf8_lossy(&payload[start..end]).into_owned());
        i = end;
    }
}

fn decode_dns_ipv4(payload: &[u8], query_id: u16, hostname: &str) -> Option<String> {
    if payload.len() < 12 {
        return None;
    }
    if u16::from_be_bytes([payload[0], payload[1]]) != query_id {
        return None;
    }
    let flags = u16::from_be_bytes([payload[2], payload[3]]);
    if flags & 0x8000 == 0 || payload[3] & 0x0F != 0 {
        return None;
    }
    let (name, after_question, _) = read_dns_name(payload, 12)?;
    if name != hostname.trim_matches('.').to_lowercase() {
        return None;
    }
    let mut offset = after_question;
    if offset + 4 > payload.len() {
        return None;
    }
    let qtype = u16::from_be_bytes([payload[offset], payload[offset + 1]]);
    let qclass = u16::from_be_bytes([payload[offset + 2], payload[offset + 3]]);
    if qtype != 1 || qclass != 1 {
        return None;
    }
    offset += 4;
    let ancount = u16::from_be_bytes([payload[6], payload[7]]) as usize;
    for _ in 0..ancount.min(MAX_ANSWERS) {
        let (_, after_record_name, _) = read_dns_name(payload, offset)?;
        offset = after_record_name;
        if offset + 10 > payload.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([payload[offset], payload[offset + 1]]);
        let rdlength = u16::from_be_bytes([payload[offset + 8], payload[offset + 9]]) as usize;
        let data_start = offset + 10;
        if data_start + rdlength > payload.len() {
            return None;
        }
        if rtype == 1 && rdlength == 4 {
            return Some(
                Ipv4Addr::new(
                    payload[data_start],
                    payload[data_start + 1],
                    payload[data_start + 2],
                    payload[data_start + 3],
                )
                .to_string(),
            );
        }
        offset = data_start + rdlength;
    }
    None
}

pub struct HttpResponse {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        let lower = name.to_lowercase();
        self.headers
            .iter()
            .find(|(k, _)| k.to_lowercase() == lower)
            .map(|(_, v)| v.as_str())
    }
}

fn read_http_response<R: Read>(
    reader: &mut BufReader<R>,
    limit: usize,
) -> Result<HttpResponse, String> {
    let mut status_line = String::new();
    let n = reader
        .read_line(&mut status_line)
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("empty HTTP response".into());
    }
    let mut parts = status_line.trim().splitn(3, ' ');
    let _version = parts.next().unwrap_or("");
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "bad HTTP status line".to_string())?;
    let reason = parts.next().unwrap_or("").to_string();

    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }

    let mut response = HttpResponse {
        status,
        reason,
        headers,
        body: Vec::new(),
    };

    if (300..400).contains(&status) {
        return Ok(response);
    }

    let chunked = response
        .header("transfer-encoding")
        .map(|v| v.to_lowercase().contains("chunked"))
        .unwrap_or(false);
    let content_length = response
        .header("content-length")
        .and_then(|v| v.trim().parse::<usize>().ok());

    if chunked {
        loop {
            let mut size_line = String::new();
            let n = reader
                .read_line(&mut size_line)
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("Incomplete HTTP chunk stream".into());
            }
            let size_part = size_line.trim().split(';').next().unwrap_or("");
            let size = usize::from_str_radix(size_part, 16).map_err(|e| e.to_string())?;
            if size == 0 {
                let mut trailer = String::new();
                let _ = reader.read_line(&mut trailer);
                break;
            }
            if size > limit.saturating_sub(response.body.len()) {
                return Err("HTTP body too large".into());
            }
            let mut chunk = vec![0u8; size];
            reader.read_exact(&mut chunk).map_err(|e| e.to_string())?;
            response.body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            reader.read_exact(&mut crlf).map_err(|e| e.to_string())?;
            if crlf != *b"\r\n" {
                return Err("Invalid chunk delimiter".into());
            }
        }
    } else if let Some(len) = content_length {
        if len > limit {
            return Err("HTTP body too large".into());
        }
        response.body.resize(len, 0);
        reader
            .read_exact(&mut response.body)
            .map_err(|e| e.to_string())?;
    } else {
        let mut buf = Vec::new();
        reader
            .by_ref()
            .take((limit + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        response.body = buf;
    }

    Ok(response)
}

fn https_request(
    connect_ip: &str,
    port: u16,
    sni: &str,
    path: &str,
    headers: &[(&str, &str)],
    timeout: u64,
    limit: usize,
) -> Result<HttpResponse, String> {
    let addrs = system_resolve(connect_ip, port)?;
    let host_header = if port == 443 {
        sni.to_string()
    } else {
        format!("{sni}:{port}")
    };
    if addrs.is_empty() {
        return Err(format!("no addresses for {connect_ip}"));
    }
    let timeout = Duration::from_secs(timeout.max(1));
    let mut last_err = String::from("connect failed");
    for addr in addrs {
        let tcp = match TcpStream::connect_timeout(&addr, timeout) {
            Ok(s) => s,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        let _ = tcp.set_read_timeout(Some(timeout));
        let _ = tcp.set_write_timeout(Some(timeout));
        let server_name =
            ServerName::try_from(sni.to_string()).map_err(|e| format!("invalid SNI {sni}: {e}"))?;
        let conn = ClientConnection::new(tls_config(), server_name)
            .map_err(|e| format!("TLS init failed: {e}"))?;
        let mut stream = StreamOwned::new(conn, tcp);
        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {USER_AGENT}\r\nConnection: close\r\n"
        );
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("host") || k.eq_ignore_ascii_case("user-agent") {
                continue;
            }
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        if let Err(e) = stream
            .write_all(req.as_bytes())
            .and_then(|_| stream.flush())
        {
            last_err = e.to_string();
            continue;
        }
        let mut reader = BufReader::new(stream);
        match read_http_response(&mut reader, limit) {
            Ok(resp) => return Ok(resp),
            Err(e) => {
                last_err = e;
                continue;
            }
        }
    }
    Err(last_err)
}

fn system_resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    (host, port)
        .to_socket_addrs()
        .map(|iter| iter.collect())
        .map_err(|e| e.to_string())
}

fn direct_request(
    url: &Url,
    headers: &[(&str, &str)],
    timeout: u64,
    limit: usize,
) -> Result<HttpResponse, String> {
    let host = url
        .host_str()
        .ok_or_else(|| "URL without host".to_string())?;
    let port = url.port_or_known_default().unwrap_or(443);
    let mut target = url.path().to_string();
    if target.is_empty() {
        target.push('/');
    }
    if let Some(q) = url.query() {
        target.push('?');
        target.push_str(q);
    }
    https_request(host, port, host, &target, headers, timeout, limit)
}

fn doh_resolve(hostname: &str, timeout: u64) -> Option<String> {
    if !doh_enabled() {
        return None;
    }
    let (query_id, query) = match encode_dns_query(hostname) {
        Ok(v) => v,
        Err(e) => {
            logging::warn(format!(
                "Skipping DoH resolve for invalid hostname {hostname}: {e}"
            ));
            return None;
        }
    };
    let deadline = Instant::now() + Duration::from_secs(timeout.max(1));
    let dns_param = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&query);
    let query_path = format!("/dns-query?dns={dns_param}");
    for (host, port, sni) in doh_resolvers() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining < Duration::from_secs(1) {
            logging::debug(format!("DoH resolve budget exhausted for {hostname}"));
            break;
        }
        let step_timeout = remaining.as_secs().clamp(1, DOH_STEP_TIMEOUT_CAP).max(1);
        let server_name = sni.unwrap_or(host);
        let headers = [("accept", "application/dns-message")];
        match https_request(
            host,
            port,
            server_name,
            &query_path,
            &headers,
            step_timeout,
            MAX_API_BODY,
        ) {
            Ok(resp) => {
                if resp.status == 200
                    && let Some(ip) = decode_dns_ipv4(&resp.body, query_id, hostname)
                {
                    return Some(ip);
                }
                logging::debug(format!(
                    "DoH resolve via {host}:{port} returned HTTP {} for {hostname}",
                    resp.status
                ));
            }
            Err(e) => {
                logging::debug(format!(
                    "DoH resolve via {host}:{port} failed for {hostname}: {e}"
                ));
            }
        }
    }
    None
}

fn resolve_hostname(hostname: &str, timeout: u64) -> Option<String> {
    let now = Instant::now();
    let provider = doh_provider();
    let key = format!("{provider}|{hostname}");
    if let Ok(cache) = dns_cache().lock()
        && let Some((ts, value)) = cache.get(&key)
        && *ts > now
    {
        return value.clone();
    }
    let ip = doh_resolve(hostname, timeout);
    let ttl = if ip.is_some() {
        POSITIVE_DNS_TTL
    } else {
        NEGATIVE_DNS_TTL
    };
    if let Ok(mut cache) = dns_cache().lock() {
        cache.insert(key, (now + Duration::from_secs(ttl), ip.clone()));
    }
    ip
}

fn fetch_via_doh(
    url: &Url,
    headers: &[(&str, &str)],
    timeout: u64,
    limit: usize,
) -> Result<HttpResponse, String> {
    let mut current = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        if current.scheme() != "https" {
            return Err(format!("Unsupported URL for DoH fetch: {current}"));
        }
        let hostname = current
            .host_str()
            .ok_or_else(|| format!("Unsupported URL for DoH fetch: {current}"))?
            .to_string();
        let ip = resolve_hostname(&hostname, timeout).ok_or_else(|| {
            format!("DNS lookup failed and DoH fallback unavailable for {hostname}")
        })?;
        logging::warn(format!(
            "Falling back to direct connection via DoH-resolved {hostname} ({ip})"
        ));
        let mut target = current.path().to_string();
        if target.is_empty() {
            target.push('/');
        }
        if let Some(q) = current.query() {
            target.push('?');
            target.push_str(q);
        }
        let port = current.port_or_known_default().unwrap_or(443);
        let resp = https_request(&ip, port, &hostname, &target, headers, timeout, limit)?;
        if (301..=308).contains(&resp.status)
            && resp.status != 304
            && resp.status != 305
            && resp.status != 306
        {
            let location = resp
                .header("location")
                .ok_or_else(|| "Redirect without Location".to_string())?;
            current = current.join(location).map_err(|e| e.to_string())?;
            continue;
        }
        if !(200..300).contains(&resp.status) {
            return Err(format!("HTTP error {} for {current}", resp.status));
        }
        return Ok(resp);
    }
    Err("Too many redirects".into())
}

fn add_cache_buster(url: &Url) -> Url {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut copy = url.clone();
    let existing = copy.query().unwrap_or("").to_string();
    let new_query = if existing.is_empty() {
        format!("t={now}")
    } else {
        format!("{existing}&t={now}")
    };
    copy.set_query(Some(&new_query));
    copy
}

fn urlopen(
    url: &Url,
    headers: &[(&str, &str)],
    timeout: u64,
    limit: usize,
) -> Result<HttpResponse, String> {
    match direct_request(url, headers, timeout, limit) {
        Ok(resp) => Ok(resp),
        Err(e) => {
            if !doh_enabled() {
                return Err(e);
            }
            logging::warn(format!(
                "Direct fetch failed for {url}: {e}; trying DoH fallback"
            ));
            fetch_via_doh(url, headers, timeout, limit)
        }
    }
}

fn urlopen_follow(
    url: &Url,
    headers: &[(&str, &str)],
    timeout: u64,
    limit: usize,
) -> Result<HttpResponse, String> {
    let mut current = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        let resp = urlopen(&current, headers, timeout, limit)?;
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            let location = resp
                .header("location")
                .ok_or_else(|| "Redirect without Location".to_string())?;
            current = current.join(location).map_err(|e| e.to_string())?;
            continue;
        }
        return Ok(resp);
    }
    Err("Too many redirects".into())
}

pub fn fetch(url: &str, timeout: u64, bypass_cache: bool, max_bytes: usize) -> String {
    let now = Instant::now();
    if !bypass_cache
        && let Ok(cache) = http_cache().lock()
        && let Some((ts, content)) = cache.get(url)
        && now.duration_since(*ts) < Duration::from_secs(300)
    {
        return content.clone();
    }
    let parsed = match Url::parse(url) {
        Ok(u) => u,
        Err(e) => {
            logging::error(format!("HTTP fetch failed for {url}: {e}"));
            return String::new();
        }
    };
    let fetch_url = if bypass_cache {
        add_cache_buster(&parsed)
    } else {
        parsed
    };
    let headers = [("User-Agent", USER_AGENT)];
    match urlopen_follow(&fetch_url, &headers, timeout, max_bytes) {
        Ok(resp) => {
            if !(200..300).contains(&resp.status) {
                logging::error(format!(
                    "HTTP fetch failed for {url}: HTTP status {} {}",
                    resp.status, resp.reason
                ));
                return String::new();
            }
            if resp.body.len() > max_bytes {
                logging::error(format!(
                    "HTTP body too large for {url} (>{} bytes), aborting",
                    max_bytes
                ));
                return String::new();
            }
            let data = String::from_utf8_lossy(&resp.body).into_owned();
            if let Ok(mut cache) = http_cache().lock() {
                cache.insert(url.to_string(), (now, data.clone()));
            }
            data
        }
        Err(e) => {
            logging::error(format!("HTTP fetch failed for {url}: {e}"));
            String::new()
        }
    }
}

pub fn fetch_text(url: &str, timeout: u64, bypass_cache: bool) -> String {
    fetch(url, timeout, bypass_cache, MAX_HOSTS_BODY)
}

pub fn fetch_api(url: &str) -> String {
    fetch(url, 10, true, MAX_API_BODY)
}

#[test]
fn http_body_limits_and_incomplete_responses() {
    let parse = |data: &str| read_http_response(&mut BufReader::new(data.as_bytes()), 4);
    assert_eq!(
        parse(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n2\r\ncd\r\n0\r\n\r\n"
        )
        .unwrap()
        .body,
        b"abcd"
    );
    assert!(parse("HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nab").is_err());
    assert!(parse("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabcde").is_err());
    assert!(parse("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n").is_err());
}

pub(super) fn fetch_prefix(url: &str) -> Option<Vec<u8>> {
    let url = add_cache_buster(&Url::parse(url).ok()?);
    let headers = [("User-Agent", USER_AGENT), ("Range", "bytes=0-1024")];
    let response = urlopen_follow(&url, &headers, 10, MAX_API_BODY).ok()?;
    (200..300)
        .contains(&response.status)
        .then_some(response.body)
}
