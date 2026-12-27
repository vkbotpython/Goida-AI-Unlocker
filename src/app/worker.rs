//! Operations sent to the background executor. Each request owns its input.

use crate::core::logging;
use crate::services::{
    dns::DnsManager,
    hosts::{HostsManager, RestoreMode},
};

pub(super) enum Operation {
    InstallHosts(String),
    UpdateHosts(String),
    RestoreHosts(RestoreMode),
    SaveHosts(String),
    SetDns(String),
    RestoreDns,
}

pub(super) enum WorkerResult {
    Success(&'static str),
    Failure { key: &'static str, error: String },
}

impl Operation {
    pub fn action(&self) -> &'static str {
        match self {
            Self::InstallHosts(_) | Self::SetDns(_) => "install",
            Self::UpdateHosts(_) => "update",
            Self::RestoreHosts(_) | Self::RestoreDns => "uninstall",
            Self::SaveHosts(_) => "save",
        }
    }

    fn messages(&self) -> (&'static str, &'static str) {
        match self {
            Self::InstallHosts(_) => ("install_success", "install_error"),
            Self::UpdateHosts(_) => ("update_success", "update_error"),
            Self::RestoreHosts(_) => ("uninstall_success", "uninstall_error"),
            Self::SaveHosts(_) => ("hosts_editor_save_success", "hosts_editor_save_error"),
            Self::SetDns(_) => ("dns_install_success", "dns_install_error"),
            Self::RestoreDns => ("dns_uninstall_success", "dns_uninstall_error"),
        }
    }

    pub fn run(self, hosts: &HostsManager, dns: &DnsManager) -> WorkerResult {
        let (success, failure) = self.messages();
        let result = match self {
            Self::InstallHosts(provider) | Self::UpdateHosts(provider) => hosts.update(&provider),
            Self::RestoreHosts(mode) => hosts.restore(mode),
            Self::SaveHosts(content) => hosts.apply(&content, "manual"),
            Self::SetDns(provider) => dns.update(&provider),
            Self::RestoreDns => dns.restore(),
        };
        let error = match result {
            Ok(true) => return WorkerResult::Success(success),
            Ok(false) => String::new(),
            Err(error) => {
                logging::error(format!("Unlock operation failed: {error}"));
                error
            }
        };
        WorkerResult::Failure {
            key: failure,
            error,
        }
    }
}

#[test]
fn operation_messages_exist_for_all_locales() {
    use crate::core::localization::{get_supported_languages, tr_lang};
    for operation in [
        Operation::InstallHosts(String::new()),
        Operation::UpdateHosts(String::new()),
        Operation::RestoreHosts(RestoreMode::Backup),
        Operation::SaveHosts(String::new()),
        Operation::SetDns(String::new()),
        Operation::RestoreDns,
    ] {
        let (success, failure) = operation.messages();
        let processing = format!("processing_{}", operation.action());
        for (lang, _) in get_supported_languages() {
            for key in [success, failure, processing.as_str()] {
                assert_ne!(tr_lang(key, Some(&lang), &[]), key, "{lang}: {key}");
            }
        }
    }
}
