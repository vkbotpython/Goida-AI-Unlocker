//! Main window state, navigation, and dispatch of user actions.

mod pages;
mod popups;
mod worker;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Subscription, Window, WindowAppearance, div, px,
};
use serde_json::Value;

use crate::core::localization::{self, tr, tr_args};
use crate::core::settings::{get_setting, set_setting};
use crate::core::{constants, logging};
use crate::platform::{is_elevated, open_target};
use crate::services::dns::{
    DNS_PROVIDER_ID, DNS_PROVIDERS, DnsManager, DnsStatusResult, get_dns_provider_servers,
    get_dns_provider_site_url,
};
use crate::services::hosts::{HostsManager, HostsStatusResult, RestoreMode, backup_body};
use crate::services::updates::{UpdateCheckResult, perform_update_check};
use crate::ui::scaling::{self, ui_scaled};
use crate::ui::{ButtonKind, button, font_family, theme};
use pages::{BackupViewerEvent, BackupViewerPage, HostsEditorEvent, HostsEditorPage};
use worker::{Operation, WorkerResult};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageKind {
    Home,
    Message,
    UninstallChoice,
    Processing,
    UpdateAvailable,
    NoUpdate,
    Donate,
    About,
    HostsEditor,
    BackupViewer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComboKind {
    Mechanism,
    Provider,
    DnsProvider,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupKind {
    Settings,
    Language,
    Scale,
    Doh,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsAction {
    Theme,
    Language,
    Scale,
    Doh,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupCloseAction {
    Close,
    Settings(SettingsAction),
}

pub struct PopupState {
    pub kind: PopupKind,
    pub opened_at: Instant,
    pub closing_at: Option<Instant>,
    pub close_action: Option<PopupCloseAction>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AnimAction {
    ToggleTheme,
    SetLanguage(String),
}

pub struct WindowAnim {
    pub start: Instant,
    pub action: AnimAction,
    pub applied: bool,
}

#[derive(Clone, Debug)]
pub struct MessageState {
    pub msg: String,
    pub success: bool,
    pub word_wrap: bool,
    pub retry_action: String,
}

#[derive(Clone, Debug)]
pub enum StatusKind {
    Hosts(HostsStatusResult),
    Dns(DnsStatusResult),
}

#[derive(Default)]
struct StatusRequest(u64);

impl StatusRequest {
    fn start(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
    fn accept<T>(&self, request: u64, result: T) -> Option<T> {
        (request == self.0).then_some(result)
    }
}

pub struct AppView {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) dark_theme: bool,
    pub(crate) hosts_manager: Arc<HostsManager>,
    pub(crate) dns_manager: Arc<DnsManager>,
    pub(crate) current_provider: String,
    pub(crate) current_mechanism: String,
    pub(crate) current_dns_provider: String,
    pub(crate) status: Option<StatusKind>,
    pub(crate) pending_update: Option<(String, String, String)>,
    pub(crate) update_badge_version: Option<String>,
    pub(crate) page: PageKind,
    pub(crate) transition_start: Option<Instant>,
    pub(crate) message: Option<MessageState>,
    pub(crate) processing_action: Option<String>,
    pub(crate) update_available: Option<(String, String, String)>,
    pub(crate) no_update: Option<(String, String)>,
    pub(crate) editor_page: Option<Entity<HostsEditorPage>>,
    pub(crate) backup_page: Option<Entity<BackupViewerPage>>,
    pub(crate) open_combo: Option<ComboKind>,
    pub(crate) popup: Option<PopupState>,
    status_request: StatusRequest,
    measured_height: f32,
    pub(crate) check_updates_running: bool,
    pub(crate) bg_update_check_running: bool,
    pub(crate) last_save_content: String,
    pending_home_width: Option<f32>,
    pub(crate) window_anim: Option<WindowAnim>,
    pub(crate) page_subscriptions: Vec<Subscription>,
    pub(crate) page_started_at: Instant,
    pub(crate) donate_copied: bool,
}

impl Focusable for AppView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hosts_manager = Arc::new(HostsManager::new());
        let dns_manager = Arc::new(DnsManager::new());
        let saved_theme = get_setting("theme").and_then(|v| v.as_str().map(|s| s.to_string()));
        let dark_theme = match saved_theme.as_deref() {
            Some("dark") => true,
            Some("light") => false,
            _ => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        theme::set_current_dark(dark_theme);
        let current_provider = if hosts_manager.is_installed("geohide") {
            "geohide".to_string()
        } else {
            "dns.malw.link".to_string()
        };
        let mut current_mechanism = match get_setting("mechanism") {
            Some(Value::String(s)) => s,
            _ => "hosts".to_string(),
        };
        if current_mechanism != "hosts" && current_mechanism != DNS_PROVIDER_ID {
            current_mechanism = "hosts".to_string();
        }
        let mut current_dns_provider = match get_setting("dns_provider") {
            Some(Value::String(s)) => s,
            _ => DNS_PROVIDER_ID.to_string(),
        };
        if !DNS_PROVIDERS.iter().any(|c| c.id == current_dns_provider) {
            current_dns_provider = DNS_PROVIDER_ID.to_string();
        }
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_display(window, |this, window, cx| {
            if let Some(display) = window.display(cx) {
                let height = f32::from(display.visible_bounds().size.height).floor() as f64;
                if height > 0.0 && height != scaling::available_screen_height() {
                    scaling::set_screen_available_height(height);
                    if this.page == PageKind::Home {
                        this.request_home_resize();
                        cx.notify();
                    }
                }
            }
        })
        .detach();

        Self {
            focus_handle,
            dark_theme,
            hosts_manager,
            dns_manager,
            current_provider,
            current_mechanism,
            current_dns_provider,
            status: None,
            pending_update: None,
            update_badge_version: None,
            page: PageKind::Home,
            transition_start: None,
            message: None,
            processing_action: None,
            update_available: None,
            no_update: None,
            editor_page: None,
            backup_page: None,
            open_combo: None,
            popup: None,
            status_request: StatusRequest::default(),
            measured_height: 0.0,
            check_updates_running: false,
            bg_update_check_running: false,
            last_save_content: String::new(),
            pending_home_width: None,
            window_anim: None,
            page_subscriptions: Vec::new(),
            page_started_at: Instant::now(),
            donate_copied: false,
        }
    }

    pub fn start_background_checks(&mut self, cx: &mut Context<Self>) {
        self.check_version_status(cx);
        self.check_for_updates_silently(cx);
    }

    fn request_home_resize(&mut self) {
        // Apply the scale before layout, then resize once the content height is known.
        let (width, _) = scaling::home_window_size(self.is_dns_mechanism());
        self.pending_home_width = Some(width);
    }

    pub fn set_page(&mut self, page: PageKind, cx: &mut Context<Self>) {
        self.page = page;
        self.transition_start = Some(Instant::now());
        self.page_started_at = Instant::now();
        self.open_combo = None;
        self.popup = None;
        cx.notify();
    }

    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.page_subscriptions.clear();
        self.page = PageKind::Home;
        self.transition_start = Some(Instant::now());
        self.message = None;
        self.processing_action = None;
        self.update_available = None;
        self.no_update = None;
        self.editor_page = None;
        self.backup_page = None;
        self.open_combo = None;
        self.popup = None;
        self.request_home_resize();
        cx.notify();
    }

    pub fn show_message(
        &mut self,
        msg: String,
        success: bool,
        word_wrap: bool,
        retry_action: &str,
        cx: &mut Context<Self>,
    ) {
        self.message = Some(MessageState {
            msg,
            success,
            word_wrap,
            retry_action: if success {
                String::new()
            } else {
                retry_action.to_string()
            },
        });
        self.set_page(PageKind::Message, cx);
    }

    pub fn show_processing(&mut self, action: &str, cx: &mut Context<Self>) {
        self.processing_action = Some(action.to_string());
        self.set_page(PageKind::Processing, cx);
    }

    pub fn show_uninstall_choice(&mut self, cx: &mut Context<Self>) {
        self.set_page(PageKind::UninstallChoice, cx);
    }

    pub fn show_donate(&mut self, cx: &mut Context<Self>) {
        self.set_page(PageKind::Donate, cx);
    }

    pub fn show_about(&mut self, cx: &mut Context<Self>) {
        self.set_page(PageKind::About, cx);
    }

    pub fn show_update_available(
        &mut self,
        local: String,
        remote: String,
        url: String,
        cx: &mut Context<Self>,
    ) {
        self.update_available = Some((local, remote, url));
        self.set_page(PageKind::UpdateAvailable, cx);
    }

    pub fn show_no_update(&mut self, local: String, remote: String, cx: &mut Context<Self>) {
        self.no_update = Some((local, remote));
        self.set_page(PageKind::NoUpdate, cx);
    }

    pub fn show_pending_update(&mut self, cx: &mut Context<Self>) {
        if let Some((local, remote, url)) = self.pending_update.clone() {
            self.show_update_available(local, remote, url, cx);
        }
    }

    pub fn show_hosts_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let manager = self.hosts_manager.clone();
        let page = cx.new(|cx| HostsEditorPage::new(manager, cx));
        let sub = cx.subscribe(
            &page,
            |this, _page, event: &HostsEditorEvent, cx| match event {
                HostsEditorEvent::Save(content) => {
                    this.begin_hosts_save(content.clone(), cx);
                }
                HostsEditorEvent::Back => {
                    this.go_home(cx);
                }
            },
        );
        self.page_subscriptions.push(sub);
        window.focus(&page.read(cx).editor_focus(cx), cx);
        self.editor_page = Some(page);
        self.set_page(PageKind::HostsEditor, cx);
    }

    pub fn show_hosts_backup_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let manager = self.hosts_manager.clone();
        let page = cx.new(|cx| BackupViewerPage::new(manager, cx));
        let sub = cx.subscribe(
            &page,
            |this, _page, event: &BackupViewerEvent, cx| match event {
                BackupViewerEvent::Restore(content) => {
                    this.begin_hosts_save(backup_body(content).to_string(), cx);
                }
                BackupViewerEvent::Back => {
                    this.go_home(cx);
                }
            },
        );
        self.page_subscriptions.push(sub);
        window.focus(&page.read(cx).editor_focus(cx), cx);
        self.backup_page = Some(page);
        self.set_page(PageKind::BackupViewer, cx);
    }

    pub fn begin_hosts_save(&mut self, content: String, cx: &mut Context<Self>) {
        self.last_save_content = content.clone();
        self.spawn_worker(Operation::SaveHosts(content), cx);
    }

    pub fn start_installation(&mut self, action: &str, cx: &mut Context<Self>) {
        let operation = match (self.is_dns_mechanism(), action) {
            (true, "uninstall") => Operation::RestoreDns,
            (false, "uninstall") => return self.show_uninstall_choice(cx),
            (true, "install" | "update") => Operation::SetDns(self.current_dns_provider.clone()),
            (false, "install") => Operation::InstallHosts(self.current_provider.clone()),
            (false, "update") => Operation::UpdateHosts(self.current_provider.clone()),
            _ => return,
        };
        self.spawn_worker(operation, cx);
    }

    fn begin_uninstall(&mut self, mode: RestoreMode, cx: &mut Context<Self>) {
        self.spawn_worker(Operation::RestoreHosts(mode), cx);
    }

    fn spawn_worker(&mut self, operation: Operation, cx: &mut Context<Self>) {
        let action = operation.action();
        self.show_processing(action, cx);
        let hosts = self.hosts_manager.clone();
        let dns = self.dns_manager.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { operation.run(&hosts, &dns) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    WorkerResult::Success(key) => this.show_message(tr(key), true, true, "", cx),
                    WorkerResult::Failure { key, error } => {
                        let hint = Self::get_error_hint(error);
                        this.show_message(
                            tr_args(key, &[("hint", &hint)]),
                            false,
                            true,
                            action,
                            cx,
                        );
                    }
                }
                this.check_version_status(cx);
            });
        })
        .detach();
    }

    fn get_error_hint(error: String) -> String {
        if !error.is_empty() {
            return error;
        }
        tr(match (cfg!(windows), is_elevated()) {
            (true, true) => "hosts_locked_hint_windows",
            (true, false) => "admin_hint_windows",
            (false, true) => "hosts_locked_hint_unix",
            (false, false) => "admin_hint_unix",
        })
    }

    pub fn retry_action(&mut self, action: &str, cx: &mut Context<Self>) {
        match action {
            "install" | "update" | "uninstall" => self.start_installation(action, cx),
            "save" => {
                if !self.last_save_content.is_empty() {
                    let content = self.last_save_content.clone();
                    self.begin_hosts_save(content, cx);
                }
            }
            "check_updates" => self.check_for_updates(cx),
            _ => {}
        }
    }

    pub fn check_version_status(&mut self, cx: &mut Context<Self>) {
        // A slow response for the previous provider must not overwrite a newer choice.
        let request = self.status_request.start();
        let hosts = self.hosts_manager.clone();
        let dns = self.dns_manager.clone();
        let is_dns = self.current_mechanism == DNS_PROVIDER_ID;
        let provider = if is_dns {
            self.current_dns_provider.clone()
        } else {
            self.current_provider.clone()
        };
        cx.spawn(async move |this, cx| {
            let status = cx
                .background_spawn(async move {
                    if is_dns {
                        StatusKind::Dns(dns.check_status(&provider))
                    } else {
                        StatusKind::Hosts(hosts.check_status(&provider))
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(status) = this.status_request.accept(request, status) {
                    this.status = Some(status);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.check_updates_running {
            return;
        }
        self.check_updates_running = true;
        self.show_processing("check_updates", cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { perform_update_check() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.check_updates_running = false;
                match result {
                    UpdateCheckResult::Ready { local, remote, url } => {
                        this.pending_update = Some((local.clone(), remote.clone(), url.clone()));
                        this.update_badge_version = Some(remote.clone());
                        this.show_update_available(local, remote, url, cx);
                    }
                    UpdateCheckResult::NoUpdate { local, remote } => {
                        this.pending_update = None;
                        this.update_badge_version = None;
                        this.show_no_update(local, remote, cx);
                    }
                    UpdateCheckResult::Error(msg) => {
                        this.show_message(msg, false, true, "check_updates", cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn check_for_updates_silently(&mut self, cx: &mut Context<Self>) {
        if self.bg_update_check_running {
            return;
        }
        self.bg_update_check_running = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { perform_update_check() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.bg_update_check_running = false;
                match result {
                    UpdateCheckResult::Ready { local, remote, url } => {
                        this.pending_update = Some((local, remote.clone(), url));
                        this.update_badge_version = Some(remote);
                        cx.notify();
                    }
                    UpdateCheckResult::NoUpdate { .. } => {
                        this.pending_update = None;
                        this.update_badge_version = None;
                        cx.notify();
                    }
                    UpdateCheckResult::Error(msg) => {
                        logging::info(format!(
                            "Silent update check finished with a message: {msg}"
                        ));
                    }
                }
            });
        })
        .detach();
    }

    pub fn on_mechanism_changed(&mut self, mechanism: String, cx: &mut Context<Self>) {
        self.current_mechanism = mechanism.clone();
        set_setting("mechanism", Value::String(mechanism));
        self.open_combo = None;
        self.request_home_resize();
        self.status = None;
        self.check_version_status(cx);
        cx.notify();
    }

    pub fn on_provider_changed(&mut self, provider: String, cx: &mut Context<Self>) {
        self.current_provider = provider;
        self.open_combo = None;
        self.status = None;
        self.check_version_status(cx);
        cx.notify();
    }

    pub fn on_dns_provider_changed(&mut self, provider: String, cx: &mut Context<Self>) {
        self.current_dns_provider = provider.clone();
        set_setting("dns_provider", Value::String(provider));
        self.open_combo = None;
        self.status = None;
        self.check_version_status(cx);
        cx.notify();
    }

    pub fn start_theme_toggle(&mut self, cx: &mut Context<Self>) {
        self.window_anim = Some(WindowAnim {
            start: Instant::now(),
            action: AnimAction::ToggleTheme,
            applied: false,
        });
        cx.notify();
    }

    pub fn start_language_change(&mut self, lang: &str, cx: &mut Context<Self>) {
        self.window_anim = Some(WindowAnim {
            start: Instant::now(),
            action: AnimAction::SetLanguage(lang.to_string()),
            applied: false,
        });
        cx.notify();
    }

    pub fn apply_scale_change(&mut self, value: &str, cx: &mut Context<Self>) {
        if value != scaling::get_ui_scale_setting() {
            scaling::save_ui_scale_setting(value);
        }
        self.request_home_resize();
        self.popup = None;
        cx.notify();
    }

    pub fn open_popup(&mut self, kind: PopupKind, cx: &mut Context<Self>) {
        self.open_combo = None;
        self.popup = Some(PopupState {
            kind,
            opened_at: Instant::now(),
            closing_at: None,
            close_action: None,
        });
        cx.notify();
    }

    pub fn close_popup(&mut self, action: PopupCloseAction, cx: &mut Context<Self>) {
        if let Some(popup) = self.popup.as_mut()
            && popup.closing_at.is_none()
        {
            popup.closing_at = Some(Instant::now());
            popup.close_action = Some(action);
            cx.notify();
        }
    }

    pub fn handle_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        match action {
            SettingsAction::Theme => self.start_theme_toggle(cx),
            SettingsAction::Language => self.open_popup(PopupKind::Language, cx),
            SettingsAction::Scale => self.open_popup(PopupKind::Scale, cx),
            SettingsAction::Doh => self.open_popup(PopupKind::Doh, cx),
        }
    }

    pub fn set_language_now(&mut self, lang: &str, cx: &mut Context<Self>) {
        let normalized = localization::set_current_language(Some(lang));
        set_setting("language", Value::String(normalized));
        cx.notify();
    }

    pub fn copy_card_number(&mut self, cx: &mut Context<Self>) {
        if self.donate_copied {
            return;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            "2202 2050 1464 4675".to_string(),
        ));
        self.donate_copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1400))
                .await;
            this.update(cx, |this, cx| {
                this.donate_copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn is_dns_mechanism(&self) -> bool {
        self.current_mechanism == DNS_PROVIDER_ID
    }

    pub fn dns_provider_servers_text(&self) -> String {
        let (ipv4, _) = get_dns_provider_servers(&self.current_dns_provider);
        ipv4.join(", ")
    }

    pub fn current_open_provider_url(&self) -> Option<&'static str> {
        if self.is_dns_mechanism() {
            get_dns_provider_site_url(&self.current_dns_provider)
        } else {
            match self.current_provider.as_str() {
                "dns.malw.link" => Some("https://github.com/ImMALWARE/dns.malw.link"),
                "geohide" => Some("https://github.com/Internet-Helper/GeoHideDNS"),
                _ => None,
            }
        }
    }

    pub fn open_current_provider_site(&self) {
        if let Some(url) = self.current_open_provider_url() {
            open_target(url);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.popup.is_some() {
            if key == "escape" {
                self.close_popup(PopupCloseAction::Close, cx);
                cx.stop_propagation();
            }
            return;
        }
        match self.page {
            PageKind::Message => {
                if key == "enter" || key == "return" {
                    if let Some(message) = &self.message {
                        if !message.retry_action.is_empty() && !message.success {
                            let action = message.retry_action.clone();
                            self.retry_action(&action, cx);
                        } else {
                            self.go_home(cx);
                        }
                    } else {
                        self.go_home(cx);
                    }
                    cx.stop_propagation();
                } else if key == "escape" {
                    self.go_home(cx);
                    cx.stop_propagation();
                }
            }
            PageKind::UninstallChoice => {
                if key == "enter" || key == "return" {
                    self.begin_uninstall(RestoreMode::Backup, cx);
                    cx.stop_propagation();
                } else if key == "escape" {
                    self.go_home(cx);
                    cx.stop_propagation();
                }
            }
            PageKind::UpdateAvailable | PageKind::NoUpdate => {
                if key == "enter" || key == "return" || key == "escape" {
                    self.go_home(cx);
                    cx.stop_propagation();
                }
            }
            PageKind::Processing => {}
            PageKind::Donate | PageKind::About => {
                if key == "escape" {
                    self.go_home(cx);
                    cx.stop_propagation();
                }
            }
            PageKind::HostsEditor | PageKind::BackupViewer => {
                if key == "escape" {
                    // If the page did not consume Escape, return to main.
                    self.go_home(cx);
                    cx.stop_propagation();
                }
            }
            PageKind::Home => {
                if key == "escape" {
                    self.open_combo = None;
                    cx.notify();
                }
            }
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fitting_width = self.pending_home_width.is_none()
            && scaling::fit_to_window_width(f32::from(window.viewport_size().width));

        // Window transition animation (theme / language)
        let mut window_opacity = 1.0f32;
        let mut animating = false;
        let mut anim_apply: Option<AnimAction> = None;
        let mut anim_done = false;
        if let Some(anim) = &mut self.window_anim {
            let elapsed = anim.start.elapsed().as_secs_f32();
            if elapsed >= 0.15 && !anim.applied {
                anim.applied = true;
                anim_apply = Some(anim.action.clone());
            }
            if elapsed < 0.15 {
                window_opacity = 1.0 - elapsed / 0.15;
                animating = true;
            } else if elapsed < 0.30 {
                window_opacity = ((elapsed - 0.15) / 0.15).clamp(0.0, 1.0);
                animating = true;
            } else {
                anim_done = true;
            }
        }
        if let Some(action) = anim_apply {
            match action {
                AnimAction::ToggleTheme => {
                    self.dark_theme = !self.dark_theme;
                    theme::set_current_dark(self.dark_theme);
                    set_setting(
                        "theme",
                        Value::String(if self.dark_theme { "dark" } else { "light" }.into()),
                    );
                }
                AnimAction::SetLanguage(lang) => {
                    self.set_language_now(&lang, cx);
                }
            }
        }
        if anim_done {
            self.window_anim = None;
        }
        if animating {
            window.request_animation_frame();
        }

        // Page fade-in
        if let Some(start) = self.transition_start {
            let elapsed = start.elapsed().as_secs_f32();
            if elapsed >= 0.18 {
                self.transition_start = None;
            } else {
                window.request_animation_frame();
            }
        }
        if self.page == PageKind::Processing {
            window.request_animation_frame();
        }

        // Popup close completion
        let mut popup_finish_action: Option<Option<PopupCloseAction>> = None;
        if let Some(popup) = &self.popup
            && let Some(closing) = popup.closing_at
            && closing.elapsed().as_secs_f32() >= 0.12
        {
            popup_finish_action = Some(popup.close_action);
        }
        if let Some(action) = popup_finish_action {
            self.popup = None;
            if let Some(PopupCloseAction::Settings(act)) = action {
                self.handle_settings_action(act, cx);
            }
            cx.notify();
        }
        let mut popup_animating = false;
        if let Some(popup) = &self.popup {
            if let Some(closing) = popup.closing_at {
                if closing.elapsed().as_secs_f32() < 0.12 {
                    popup_animating = true;
                }
            } else if popup.opened_at.elapsed().as_secs_f32() < 0.12 {
                popup_animating = true;
            }
        }
        if popup_animating {
            window.request_animation_frame();
        }

        let dark = self.dark_theme;
        theme::set_current_dark(dark);
        if !matches!(self.page, PageKind::HostsEditor | PageKind::BackupViewer)
            && !self.focus_handle.is_focused(window)
        {
            self.focus_handle.focus(window, cx);
        }
        let p = theme::palette(dark);

        let page_alpha = self
            .transition_start
            .map(|start| (start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0))
            .unwrap_or(1.0);

        let title_bar = self.render_title_bar(window, cx);

        let content: gpui::AnyElement = if self.page == PageKind::Home {
            self.render_home_wrapper(window, cx, fitting_width)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .w_full()
                .opacity(page_alpha)
                .child(self.render_page(window, cx))
                .into_any_element()
        };

        let show_badge = self.page == PageKind::Home && self.pending_update.is_some();
        let badge = if show_badge {
            Some(self.render_update_badge(window, cx).into_any_element())
        } else {
            None
        };

        div()
            .id("main-container")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.bg)
            // Windows already clips the native frame to its own corner radius.
            .when(!cfg!(windows), |el| el.rounded(px(ui_scaled(16.0))))
            .overflow_hidden()
            .font_family(font_family())
            .text_color(p.text)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(title_bar)
            .child(content)
            .when(badge.is_some(), |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(ui_scaled(20.0)))
                        .flex()
                        .justify_center()
                        .child(badge.unwrap()),
                )
            })
            .opacity(window_opacity)
    }
}

impl AppView {
    fn render_title_bar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let dark = self.dark_theme;
        let p = theme::palette(dark);
        let drag_area = div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .pl(px(ui_scaled(12.0)))
            .font_family(font_family())
            .text_color(p.title_text)
            .text_size(px(ui_scaled(13.0)))
            .font_weight(gpui::FontWeight::BOLD)
            .child(constants::WINDOW_TITLE)
            .window_control_area(gpui::WindowControlArea::Drag)
            .when(!cfg!(windows), |el| {
                el.on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.start_window_move();
                })
            });
        div()
            .id("title-bar")
            .flex_shrink_0()
            .h(px(ui_scaled(32.0)))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .pr(px(ui_scaled(8.0)))
            .child(drag_area)
            .child(button(
                "title-minimize",
                "─",
                ButtonKind::TitleButton,
                dark,
                true,
                None,
                cx.listener(|_, _: &ClickEvent, window, _| {
                    window.minimize_window();
                }),
            ))
            .child(button(
                "title-close",
                "×",
                ButtonKind::TitleClose,
                dark,
                true,
                None,
                cx.listener(|_, _: &ClickEvent, window, cx| {
                    window.remove_window();
                    cx.quit();
                }),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_provider_status_is_discarded() {
        let mut requests = StatusRequest::default();
        let first = requests.start();
        let second = requests.start();
        assert_eq!(requests.accept(second, "new"), Some("new"));
        assert_eq!(requests.accept(first, "old"), None);
    }
}
