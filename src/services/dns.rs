use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::core::constants::{
    COLOR_ERROR, COLOR_SUCCESS, GEOHIDE_DNS_SERVERS, GEOHIDE_DNS_SERVERS_IPV6,
    GEOHIDE_DNS_SITE_URL, MALW_DNS_SERVERS, MALW_DNS_SERVERS_IPV6, MALW_DNS_SITE_URL,
    XBOX_DNS_SERVERS, XBOX_DNS_SERVERS_IPV6, XBOX_DNS_SITE_URL,
};
use crate::core::settings::{get_setting, try_set_setting};
use crate::core::{localization, logging};
use crate::platform::{command_exists, is_elevated, run_command, run_elevated_ps};

pub const DNS_PROVIDER_ID: &str = "xbox-dns";
const ORIGINAL_DNS_SETTING_KEY: &str = "original_dns_servers";
const INSTALL_CACHE_TTL: Duration = Duration::from_secs(30);

pub struct DnsProviderConfig {
    pub id: &'static str,
    pub name_key: &'static str,
    pub ipv4: &'static [&'static str],
    pub ipv6: &'static [&'static str],
    pub site_url: &'static str,
}

pub const DNS_PROVIDERS: [DnsProviderConfig; 3] = [
    DnsProviderConfig {
        id: "xbox-dns",
        name_key: "provider_xbox_dns",
        ipv4: &XBOX_DNS_SERVERS,
        ipv6: &XBOX_DNS_SERVERS_IPV6,
        site_url: XBOX_DNS_SITE_URL,
    },
    DnsProviderConfig {
        id: "geohide-dns",
        name_key: "provider_geohide_dns",
        ipv4: &GEOHIDE_DNS_SERVERS,
        ipv6: &GEOHIDE_DNS_SERVERS_IPV6,
        site_url: GEOHIDE_DNS_SITE_URL,
    },
    DnsProviderConfig {
        id: "malw-dns",
        name_key: "provider_malw_dns",
        ipv4: &MALW_DNS_SERVERS,
        ipv6: &MALW_DNS_SERVERS_IPV6,
        site_url: MALW_DNS_SITE_URL,
    },
];

pub fn provider_config(provider_id: &str) -> &'static DnsProviderConfig {
    DNS_PROVIDERS
        .iter()
        .find(|c| c.id == provider_id)
        .unwrap_or(&DNS_PROVIDERS[0])
}

pub fn get_dns_providers() -> Vec<(String, String)> {
    DNS_PROVIDERS
        .iter()
        .map(|cfg| (localization::tr(cfg.name_key), cfg.id.to_string()))
        .collect()
}

pub fn get_dns_provider_servers(
    provider_id: &str,
) -> (&'static [&'static str], &'static [&'static str]) {
    let cfg = provider_config(provider_id);
    (cfg.ipv4, cfg.ipv6)
}

pub fn get_dns_provider_site_url(provider_id: &str) -> Option<&'static str> {
    DNS_PROVIDERS
        .iter()
        .find(|c| c.id == provider_id)
        .map(|c| c.site_url)
}

fn virtual_adapter_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)vmware|virtualbox|vbox|hyper-v|wsl|loopback|wi-fi direct|bluetooth|microsoft kernel|virtual").unwrap()
    })
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

#[derive(Clone, Debug)]
pub struct DnsStatusResult {
    pub key: String,
    pub color: String,
    pub date: String,
}

pub struct DnsManager {
    threading_lock: Mutex<()>,
    install_cache: Mutex<HashMap<String, bool>>,
    install_cache_ts: Mutex<HashMap<String, Instant>>,
}

impl DnsManager {
    pub fn new() -> Self {
        Self {
            threading_lock: Mutex::new(()),
            install_cache: Mutex::new(HashMap::new()),
            install_cache_ts: Mutex::new(HashMap::new()),
        }
    }

    pub fn is_installed(&self, provider: &str) -> bool {
        let _guard = self
            .threading_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !DNS_PROVIDERS.iter().any(|c| c.id == provider) {
            return false;
        }
        let now = Instant::now();
        if let (Ok(cache), Ok(ts)) = (self.install_cache.lock(), self.install_cache_ts.lock())
            && let Some(t) = ts.get(provider)
            && now.duration_since(*t) < INSTALL_CACHE_TTL
        {
            return *cache.get(provider).unwrap_or(&false);
        }
        let (ipv4_servers, _) = get_dns_provider_servers(provider);
        let active = self.get_active_interfaces();
        let mut result = false;
        for iface in active {
            let Ok(current) = self.get_interface_dns(&iface) else {
                continue;
            };
            if !current.is_empty() && ipv4_servers.iter().all(|s| current.iter().any(|c| c == s)) {
                result = true;
                break;
            }
        }
        if let Ok(mut cache) = self.install_cache.lock() {
            cache.insert(provider.to_string(), result);
        }
        if let Ok(mut ts) = self.install_cache_ts.lock() {
            ts.insert(provider.to_string(), now);
        }
        result
    }

    pub fn invalidate_install_cache(&self) {
        if let Ok(mut cache) = self.install_cache.lock() {
            cache.clear();
        }
        if let Ok(mut ts) = self.install_cache_ts.lock() {
            ts.clear();
        }
    }

    pub fn get_cached_install_state(&self, provider: &str) -> bool {
        self.install_cache
            .lock()
            .ok()
            .and_then(|c| c.get(provider).copied())
            .unwrap_or(false)
    }

    pub fn update(&self, provider: &str) -> Result<bool, String> {
        if !DNS_PROVIDERS.iter().any(|c| c.id == provider) {
            return Err(format!("Unknown DNS provider: {provider}"));
        }
        let (ipv4, ipv6) = get_dns_provider_servers(provider);
        let _guard = self
            .threading_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let active = self.get_active_interfaces();
        if active.is_empty() {
            return Err("No active network interfaces found".into());
        }
        self.save_original_dns(&active)?;
        let result = self.apply_dns_to_all(&active, ipv4, ipv6);
        self.invalidate_install_cache();
        let ok = result?;
        if ok {
            self.flush_dns_cache();
        }
        Ok(ok)
    }

    pub fn restore(&self) -> Result<bool, String> {
        let _guard = self
            .threading_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut snapshot = match get_setting(ORIGINAL_DNS_SETTING_KEY) {
            Some(Value::Object(map)) if !map.is_empty() => map,
            _ => return Err("No saved DNS configuration".into()),
        };
        let active: Vec<_> = self
            .get_active_interfaces()
            .into_iter()
            .filter(|name| snapshot.contains_key(name))
            .collect();
        if active.is_empty() {
            return Err("No saved network interfaces are active".into());
        }
        let result = self.restore_original_dns(&active, &snapshot);
        self.invalidate_install_cache();
        let ok = result?;
        if ok {
            self.flush_dns_cache();
            for name in active {
                snapshot.remove(&name);
            }
            try_set_setting(
                ORIGINAL_DNS_SETTING_KEY,
                if snapshot.is_empty() {
                    Value::Null
                } else {
                    Value::Object(snapshot)
                },
            )?;
        }
        Ok(ok)
    }

    pub fn check_status(&self, provider: &str) -> DnsStatusResult {
        let (ipv4, _) = get_dns_provider_servers(provider);
        let servers_text = ipv4.join(", ");
        if self.is_installed(provider) {
            DnsStatusResult {
                key: "installed".into(),
                color: COLOR_SUCCESS.into(),
                date: servers_text,
            }
        } else {
            DnsStatusResult {
                key: "not_installed".into(),
                color: COLOR_ERROR.into(),
                date: servers_text,
            }
        }
    }

    fn save_original_dns(&self, active: &[String]) -> Result<(), String> {
        let mut snapshot = match get_setting(ORIGINAL_DNS_SETTING_KEY) {
            Some(Value::Object(existing)) => existing,
            _ => Map::new(),
        };
        for iface in active {
            if snapshot.contains_key(iface) {
                continue;
            }
            // A failed read must never be recorded as automatic DNS.
            let dns = if cfg!(windows) {
                self.configured_dns_windows(iface)?
            } else {
                self.get_interface_dns(iface)?
            };
            let source = if dns.is_empty() { "dhcp" } else { "static" };
            snapshot.insert(iface.clone(), json!({"source": source, "servers": dns}));
        }
        try_set_setting(ORIGINAL_DNS_SETTING_KEY, Value::Object(snapshot))
    }

    fn restore_original_dns(
        &self,
        active: &[String],
        snapshot: &Map<String, Value>,
    ) -> Result<bool, String> {
        let lookup = |iface: &str| -> Option<(String, Vec<String>)> {
            let entry = snapshot.get(iface)?.as_object()?;
            let source = entry
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("dhcp")
                .to_string();
            let servers = entry
                .get("servers")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Some((source, servers))
        };
        if cfg!(windows) && !is_elevated() {
            let mut commands = Vec::new();
            for iface in active {
                if let Some((source, servers)) = lookup(iface) {
                    if source == "static" && !servers.is_empty() {
                        commands.push(self.build_set_dns_ps(iface, &servers));
                    } else {
                        commands.push(Self::build_reset_dns_ps(iface));
                    }
                } else {
                    commands.push(Self::build_reset_dns_ps(iface));
                }
            }
            if !commands.is_empty() {
                return run_elevated_ps(&commands.join("; "), &active.join(", "), 120);
            }
            return Ok(true);
        }
        let mut ok = true;
        for iface in active {
            if let Some((source, servers)) = lookup(iface) {
                if source == "static" && !servers.is_empty() {
                    let (v6, v4): (Vec<_>, Vec<_>) =
                        servers.into_iter().partition(|ip| ip.contains(':'));
                    ok = self.set_interface_dns(iface, &v4, &v6)? && ok;
                } else {
                    ok = self.reset_interface_dns(iface)? && ok;
                }
            } else {
                ok = self.reset_interface_dns(iface)? && ok;
            }
        }
        Ok(ok)
    }

    fn get_active_interfaces(&self) -> Vec<String> {
        if cfg!(windows) {
            self.get_active_interfaces_windows()
        } else if cfg!(target_os = "macos") {
            self.get_active_services_macos()
        } else {
            self.get_active_interfaces_linux()
        }
    }

    fn get_active_interfaces_windows(&self) -> Vec<String> {
        let ps_script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-NetAdapter | Where-Object { $_.Status -eq 'Up' } | Select-Object -ExpandProperty Name";
        let (code, output) = run_command(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                ps_script,
            ],
            30,
        );
        if code != 0 {
            return Vec::new();
        }
        output
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .filter(|l| !virtual_adapter_regex().is_match(l))
            .collect()
    }

    fn get_active_services_macos(&self) -> Vec<String> {
        let (code, output) = run_command(&["networksetup", "-listallnetworkservices"], 30);
        if code != 0 {
            return Vec::new();
        }
        output
            .lines()
            .skip(1)
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('*'))
            .collect()
    }

    fn get_active_interfaces_linux(&self) -> Vec<String> {
        let (code, output) = run_command(&["ip", "-o", "link", "show", "up"], 30);
        if code != 0 {
            return Vec::new();
        }
        let mut ifaces = Vec::new();
        for line in output.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 2 {
                let name = parts[1].trim();
                if !name.is_empty() && name != "lo" {
                    ifaces.push(name.to_string());
                }
            }
        }
        ifaces
    }

    fn get_interface_dns(&self, iface: &str) -> Result<Vec<String>, String> {
        if cfg!(windows) {
            self.get_interface_dns_windows(iface)
        } else if cfg!(target_os = "macos") {
            self.get_interface_dns_macos(iface)
        } else {
            self.get_interface_dns_linux(iface)
        }
    }

    fn get_interface_dns_windows(&self, iface: &str) -> Result<Vec<String>, String> {
        let safe = ps_escape(iface);
        let ps_script = format!(
            "$ErrorActionPreference = 'Stop'; Get-DnsClientServerAddress -InterfaceAlias '{safe}' | Select-Object -ExpandProperty ServerAddresses"
        );
        let (code, output) = run_command(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &ps_script,
            ],
            30,
        );
        if code != 0 {
            return Err(format!("Cannot read DNS for {iface}: {output}"));
        }
        Ok(output
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }

    fn configured_dns_windows(&self, iface: &str) -> Result<Vec<String>, String> {
        // Keep only explicitly configured addresses. Adapter status also includes DHCP leases.
        let script = format!(
            r#"$ErrorActionPreference = 'Stop'
            $guid = (Get-NetAdapter -InterfaceAlias '{}').InterfaceGuid
            if (!$guid) {{ throw 'Missing interface GUID' }}
            foreach ($family in 'Tcpip', 'Tcpip6') {{
                $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$family\Parameters\Interfaces\$guid"
                if (Test-Path -LiteralPath $key) {{ (Get-ItemProperty -LiteralPath $key).NameServer }}
            }}"#,
            ps_escape(iface)
        );
        let (code, output) = run_command(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &script,
            ],
            30,
        );
        if code != 0 {
            return Err(format!("Cannot read configured DNS for {iface}: {output}"));
        }
        output
            .split([',', ';'])
            .flat_map(str::split_whitespace)
            .map(|ip| {
                ip.parse::<std::net::IpAddr>()
                    .map(|addr| addr.to_string())
                    .map_err(|_| format!("Invalid DNS address on {iface}: {ip}"))
            })
            .collect()
    }

    fn get_interface_dns_macos(&self, service: &str) -> Result<Vec<String>, String> {
        let (code, output) = run_command(&["networksetup", "-getdnsservers", service], 30);
        if code != 0 {
            return Err(format!("Cannot read DNS for {service}: {output}"));
        }
        let lines: Vec<String> = output
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.len() == 1 && lines[0].contains("aren't any") {
            return Ok(Vec::new());
        }
        Ok(lines)
    }

    fn get_interface_dns_linux(&self, iface: &str) -> Result<Vec<String>, String> {
        let (code, output) = run_command(&["resolvectl", "dns", iface], 30);
        if code == 0
            && let Some((_, part)) = output.split_once(':')
        {
            return Ok(part.split_whitespace().map(|s| s.to_string()).collect());
        }
        let (code, output) = run_command(
            &[
                "nmcli",
                "--escape",
                "no",
                "-g",
                "IP4.DNS,IP6.DNS",
                "device",
                "show",
                iface,
            ],
            30,
        );
        if code != 0 {
            return Err(format!("Cannot read DNS for {iface}: {output}"));
        }
        Ok(output.split_whitespace().map(str::to_owned).collect())
    }

    fn apply_dns_to_all(
        &self,
        active: &[String],
        ipv4_servers: &[&str],
        ipv6_servers: &[&str],
    ) -> Result<bool, String> {
        if cfg!(windows) && !is_elevated() {
            let servers: Vec<String> = ipv4_servers
                .iter()
                .chain(ipv6_servers.iter())
                .map(|s| s.to_string())
                .collect();
            let script = active
                .iter()
                .map(|iface| self.build_set_dns_ps(iface, &servers))
                .collect::<Vec<_>>()
                .join("; ");
            return run_elevated_ps(&script, &active.join(", "), 120);
        }
        let mut ok = true;
        for iface in active {
            let servers_v4: Vec<String> = ipv4_servers.iter().map(|s| s.to_string()).collect();
            let servers_v6: Vec<String> = ipv6_servers.iter().map(|s| s.to_string()).collect();
            ok = self.set_interface_dns(iface, &servers_v4, &servers_v6)? && ok;
        }
        Ok(ok)
    }

    fn build_set_dns_ps(&self, iface: &str, servers: &[String]) -> String {
        let safe_iface = ps_escape(iface);
        let quoted = servers
            .iter()
            .map(|s| format!("'{}'", ps_escape(s)))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Set-DnsClientServerAddress -InterfaceAlias '{safe_iface}' -ServerAddresses ({quoted}) -ErrorAction Stop"
        )
    }

    fn build_reset_dns_ps(iface: &str) -> String {
        format!(
            "Set-DnsClientServerAddress -InterfaceAlias '{}' -ResetServerAddresses -ErrorAction Stop",
            ps_escape(iface)
        )
    }

    fn set_interface_dns(
        &self,
        iface: &str,
        ipv4: &[String],
        ipv6: &[String],
    ) -> Result<bool, String> {
        if cfg!(windows) {
            self.set_interface_dns_windows(iface, ipv4, ipv6)
        } else if cfg!(target_os = "macos") {
            let mut servers = ipv4.to_vec();
            servers.extend(ipv6.iter().cloned());
            Ok(self.set_interface_dns_macos(iface, &servers))
        } else {
            let mut servers = ipv4.to_vec();
            servers.extend(ipv6.iter().cloned());
            Ok(self.set_interface_dns_linux(iface, &servers))
        }
    }

    fn set_interface_dns_windows(
        &self,
        iface: &str,
        ipv4: &[String],
        ipv6: &[String],
    ) -> Result<bool, String> {
        let mut servers = ipv4.to_vec();
        servers.extend(ipv6.iter().cloned());
        let ps_script = self.build_set_dns_ps(iface, &servers);
        let (code, output) = run_command(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &ps_script,
            ],
            30,
        );
        if code == 0 {
            return Ok(true);
        }
        if !is_elevated() {
            return run_elevated_ps(&ps_script, iface, 120);
        }
        logging::warn(format!(
            "Direct Set-DnsClientServerAddress failed on {iface}: {}",
            output.trim()
        ));
        if self.set_interface_dns_netsh(iface, ipv4, ipv6) {
            return Ok(true);
        }
        logging::error(format!(
            "Failed to set DNS on {iface} even with admin rights"
        ));
        Ok(false)
    }

    fn set_interface_dns_netsh(&self, iface: &str, ipv4: &[String], ipv6: &[String]) -> bool {
        let mut ok = true;
        if let Some(first) = ipv4.first() {
            let (code, _) = run_command(
                &[
                    "netsh",
                    "interface",
                    "ip",
                    "set",
                    "dns",
                    &format!("name={iface}"),
                    "source=static",
                    &format!("addr={first}"),
                    "register=primary",
                    "validate=no",
                ],
                30,
            );
            ok = code == 0 && ok;
            for (index, extra) in ipv4.iter().skip(1).enumerate() {
                let (code, _) = run_command(
                    &[
                        "netsh",
                        "interface",
                        "ip",
                        "add",
                        "dns",
                        &format!("name={iface}"),
                        &format!("addr={extra}"),
                        &format!("index={}", index + 2),
                        "validate=no",
                    ],
                    30,
                );
                ok = code == 0 && ok;
            }
        }
        if let Some(first) = ipv6.first() {
            let (code, _) = run_command(
                &[
                    "netsh",
                    "interface",
                    "ipv6",
                    "set",
                    "dns",
                    &format!("name={iface}"),
                    "source=static",
                    &format!("address={first}"),
                    "validate=no",
                ],
                30,
            );
            ok = code == 0 && ok;
            for extra in ipv6.iter().skip(1) {
                let (code, _) = run_command(
                    &[
                        "netsh",
                        "interface",
                        "ipv6",
                        "add",
                        "dns",
                        &format!("name={iface}"),
                        &format!("address={extra}"),
                        "validate=no",
                    ],
                    30,
                );
                ok = code == 0 && ok;
            }
        }
        if ipv4.is_empty() && ipv6.is_empty() {
            ok = self.reset_interface_dns(iface).unwrap_or(false) && ok;
        }
        ok
    }

    fn set_interface_dns_macos(&self, service: &str, servers: &[String]) -> bool {
        let mut args: Vec<&str> = vec!["networksetup", "-setdnsservers", service];
        for s in servers {
            args.push(s.as_str());
        }
        let (code, output) = run_command(&args, 30);
        if code != 0 {
            logging::error(format!("Failed to set DNS on {service}: {}", output.trim()));
            return false;
        }
        true
    }

    fn set_interface_dns_linux(&self, iface: &str, servers: &[String]) -> bool {
        let mut args: Vec<&str> = vec!["resolvectl", "dns", iface];
        for s in servers {
            args.push(s.as_str());
        }
        let (code, output) = run_command(&args, 30);
        if code == 0 {
            return true;
        }
        if self.set_interface_dns_nmcli(iface, servers) {
            return true;
        }
        logging::error(format!("Failed to set DNS on {iface}: {}", output.trim()));
        false
    }

    fn set_interface_dns_nmcli(&self, iface: &str, servers: &[String]) -> bool {
        if !command_exists("nmcli") {
            return false;
        }
        // Match resolvectl's runtime override without rewriting the connection profile.
        let (v6, v4): (Vec<_>, Vec<_>) = servers
            .iter()
            .map(String::as_str)
            .partition(|ip| ip.contains(':'));
        let ignore_auto = if servers.is_empty() { "no" } else { "yes" };
        let (code, _) = run_command(
            &[
                "nmcli",
                "device",
                "modify",
                iface,
                "ipv4.dns",
                &v4.join(","),
                "ipv6.dns",
                &v6.join(","),
                "ipv4.ignore-auto-dns",
                ignore_auto,
                "ipv6.ignore-auto-dns",
                ignore_auto,
            ],
            30,
        );
        code == 0
    }

    fn reset_interface_dns(&self, iface: &str) -> Result<bool, String> {
        if cfg!(windows) {
            let mut ok4 = true;
            let mut ok6 = true;
            let (code, output) = run_command(
                &[
                    "netsh",
                    "interface",
                    "ip",
                    "set",
                    "dns",
                    &format!("name={iface}"),
                    "source=dhcp",
                    "validate=no",
                ],
                30,
            );
            if code != 0 {
                logging::warn(format!(
                    "Direct netsh reset ipv4 failed on {iface}: {}",
                    output.trim()
                ));
                ok4 = false;
            }
            let (code6, out6) = run_command(
                &[
                    "netsh",
                    "interface",
                    "ipv6",
                    "set",
                    "dns",
                    &format!("name={iface}"),
                    "source=auto",
                    "validate=no",
                ],
                30,
            );
            if code6 != 0 {
                logging::warn(format!(
                    "Direct netsh reset ipv6 failed on {iface}: {}",
                    out6.trim()
                ));
                ok6 = false;
            }
            if ok4 && ok6 {
                return Ok(true);
            }
            if !is_elevated() {
                return run_elevated_ps(&Self::build_reset_dns_ps(iface), iface, 120);
            }
            logging::error(format!(
                "Failed to reset DNS on {iface} even with admin rights"
            ));
            return Ok(false);
        }
        if cfg!(target_os = "macos") {
            let (code, output) =
                run_command(&["networksetup", "-setdnsservers", iface, "Empty"], 30);
            if code != 0 {
                logging::error(format!("Failed to reset DNS on {iface}: {}", output.trim()));
                return Ok(false);
            }
            return Ok(true);
        }
        let (code, output) = run_command(&["resolvectl", "revert", iface], 30);
        if code == 0 {
            return Ok(true);
        }
        if self.set_interface_dns_nmcli(iface, &[]) {
            return Ok(true);
        }
        logging::error(format!("Failed to reset DNS on {iface}: {}", output.trim()));
        Ok(false)
    }

    fn flush_dns_cache(&self) {
        if cfg!(windows) {
            let _ = run_command(&["ipconfig", "/flushdns"], 30);
        } else if cfg!(target_os = "macos") {
            let _ = run_command(&["dscacheutil", "-flushcache"], 30);
            let _ = run_command(&["killall", "-HUP", "mDNSResponder"], 30);
        } else {
            let _ = run_command(&["resolvectl", "flush-caches"], 30);
        }
    }
}
