//! Hosts, DNS and application updates. Services can run without a GPUI window.

pub mod dns;
pub mod hosts;
mod http_client;
pub mod updates;

pub use http_client::{
    DOH_DEFAULT_PROVIDER, DOH_ENABLED_SETTING, DOH_PROVIDER_SETTING, DOH_RESOLVER_OPTIONS,
};
