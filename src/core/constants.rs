//! Application metadata, provider defaults and paths shared across modules.

use std::path::PathBuf;
use std::sync::OnceLock;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const WINDOW_TITLE: &str = "Goida AI Unlocker";

pub const COLOR_SUCCESS: &str = "#43b581";
pub const COLOR_ERROR: &str = "#e06c75";

pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/AvenCores/Goida-AI-Unlocker/releases/latest";
pub const GITHUB_RELEASES_PAGE_URL: &str =
    "https://github.com/AvenCores/Goida-AI-Unlocker/releases/latest";
pub const GITLAB_PROJECT: &str = "https://gitlab.com/avencores/Goida-AI-Unlocker";
pub const GITLAB_TAGS_API_URL: &str = "https://gitlab.com/api/v4/projects/avencores%2Fgoida-ai-unlocker/repository/tags?per_page=10&order_by=version&sort=desc";

pub const HOSTS_BACKUP_PREFIX: &str = "hosts_backup_";

pub const HOSTS_SOURCE_URLS: [(&str, &str); 2] = [
    (
        "dns.malw.link",
        "https://raw.githubusercontent.com/ImMALWARE/dns.malw.link/refs/heads/master/hosts",
    ),
    (
        "geohide",
        "https://github.com/Internet-Helper/GeoHideDNS/raw/refs/heads/main/hosts/hosts",
    ),
];

pub fn hosts_source_url(provider: &str) -> &'static str {
    HOSTS_SOURCE_URLS
        .iter()
        .find(|(id, _)| *id == provider)
        .map(|(_, url)| *url)
        .unwrap_or(HOSTS_SOURCE_URLS[0].1)
}

// Xbox DNS
pub const XBOX_DNS_PRIMARY_IPV4: &str = "111.88.96.54";
pub const XBOX_DNS_SECONDARY_IPV4: &str = "111.88.96.55";
pub const XBOX_DNS_PRIMARY_IPV6: &str = "2a00:ab00:1233:26::50";
pub const XBOX_DNS_SECONDARY_IPV6: &str = "2a00:ab00:1233:26::51";
pub const XBOX_DNS_SERVERS: [&str; 2] = [XBOX_DNS_PRIMARY_IPV4, XBOX_DNS_SECONDARY_IPV4];
pub const XBOX_DNS_SERVERS_IPV6: [&str; 2] = [XBOX_DNS_PRIMARY_IPV6, XBOX_DNS_SECONDARY_IPV6];
pub const XBOX_DNS_SITE_URL: &str = "https://xbox-dns.ru";
pub const XBOX_DNS_DOT_HOST: &str = "xbox-dns.ru";

// GeoHide DNS
pub const GEOHIDE_DNS_PRIMARY_IPV4: &str = "45.155.204.190";
pub const GEOHIDE_DNS_SECONDARY_IPV4: &str = "37.230.192.51";
pub const GEOHIDE_DNS_TERTIARY_IPV4: &str = "95.182.120.241";
pub const GEOHIDE_DNS_PRIMARY_IPV6: &str = "2a0c:9300:0:54::1";
pub const GEOHIDE_DNS_SERVERS: [&str; 3] = [
    GEOHIDE_DNS_PRIMARY_IPV4,
    GEOHIDE_DNS_SECONDARY_IPV4,
    GEOHIDE_DNS_TERTIARY_IPV4,
];
pub const GEOHIDE_DNS_SERVERS_IPV6: [&str; 1] = [GEOHIDE_DNS_PRIMARY_IPV6];
pub const GEOHIDE_DNS_SITE_URL: &str = "https://dns.geohide.ru";
pub const GEOHIDE_DNS_DOT_HOST: &str = "dns.geohide.ru";

// dns.malw.link
pub const MALW_DNS_PRIMARY_IPV4: &str = "179.254.166.171";
pub const MALW_DNS_SECONDARY_IPV4: &str = "164.5.224.81";
pub const MALW_DNS_PRIMARY_IPV6: &str = "2a12:bec4:1bb0:27dd::2";
pub const MALW_DNS_SECONDARY_IPV6: &str = "2a13:82c0:0:d::3";
pub const MALW_DNS_SERVERS: [&str; 2] = [MALW_DNS_PRIMARY_IPV4, MALW_DNS_SECONDARY_IPV4];
pub const MALW_DNS_SERVERS_IPV6: [&str; 2] = [MALW_DNS_PRIMARY_IPV6, MALW_DNS_SECONDARY_IPV6];
pub const MALW_DNS_SITE_URL: &str = "https://info.dns.malw.link";

pub const LAYOUT_FILLER: &str = "\u{3164}";

fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(std::env::temp_dir)
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("GOIDA_DEBUG_DATA_DIR") {
        return PathBuf::from(dir);
    }
    home_dir().join(".goida-ai-unlocker")
}

pub fn hosts_backup_dir() -> PathBuf {
    app_data_dir().join("hosts-backups")
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn hosts_path() -> &'static PathBuf {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        if cfg!(windows) {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            let sysnative = PathBuf::from(&root)
                .join("Sysnative")
                .join("drivers")
                .join("etc")
                .join("hosts");
            if sysnative.exists() {
                return sysnative;
            }
            PathBuf::from(root)
                .join("System32")
                .join("drivers")
                .join("etc")
                .join("hosts")
        } else {
            PathBuf::from("/etc/hosts")
        }
    })
}

pub const MONTH_NAME_ALIASES: [(&str, usize); 36] = [
    ("январь", 0),
    ("января", 0),
    ("january", 0),
    ("февраль", 1),
    ("февраля", 1),
    ("february", 1),
    ("март", 2),
    ("марта", 2),
    ("march", 2),
    ("апрель", 3),
    ("апреля", 3),
    ("april", 3),
    ("май", 4),
    ("мая", 4),
    ("may", 4),
    ("июнь", 5),
    ("июня", 5),
    ("june", 5),
    ("июль", 6),
    ("июля", 6),
    ("july", 6),
    ("август", 7),
    ("августа", 7),
    ("august", 7),
    ("сентябрь", 8),
    ("сентября", 8),
    ("september", 8),
    ("октябрь", 9),
    ("октября", 9),
    ("october", 9),
    ("ноябрь", 10),
    ("ноября", 10),
    ("november", 10),
    ("декабрь", 11),
    ("декабря", 11),
    ("december", 11),
];

pub fn month_names(lang: &str) -> &'static [&'static str; 12] {
    match lang {
        "ru" => &[
            "января",
            "февраля",
            "марта",
            "апреля",
            "мая",
            "июня",
            "июля",
            "августа",
            "сентября",
            "октября",
            "ноября",
            "декабря",
        ],
        "en" => &[
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
        "de" => &[
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ],
        "uk" => &[
            "січня",
            "лютого",
            "березня",
            "квітня",
            "травня",
            "червня",
            "липня",
            "серпня",
            "вересня",
            "жовтня",
            "листопада",
            "грудня",
        ],
        "be" => &[
            "студзеня",
            "лютага",
            "сакавіка",
            "красавіка",
            "траўня",
            "чэрвеня",
            "ліпеня",
            "жніўня",
            "верасня",
            "кастрычніка",
            "лістапада",
            "снежня",
        ],
        "kk" => &[
            "қаңтар",
            "ақпан",
            "наурыз",
            "сәуір",
            "мамыр",
            "маусым",
            "шілде",
            "тамыз",
            "қыркүйек",
            "қазан",
            "қараша",
            "желтоқсан",
        ],
        "fr" => &[
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ],
        "pl" => &[
            "stycznia",
            "lutego",
            "marca",
            "kwietnia",
            "maja",
            "czerwca",
            "lipca",
            "sierpnia",
            "września",
            "października",
            "listopada",
            "grudnia",
        ],
        "es" => &[
            "enero",
            "febrero",
            "marzo",
            "abril",
            "mayo",
            "junio",
            "julio",
            "agosto",
            "septiembre",
            "octubre",
            "noviembre",
            "diciembre",
        ],
        "pt" => &[
            "janeiro",
            "fevereiro",
            "março",
            "abril",
            "maio",
            "junho",
            "julho",
            "agosto",
            "setembro",
            "outubro",
            "novembro",
            "dezembro",
        ],
        "it" => &[
            "gennaio",
            "febbraio",
            "marzo",
            "aprile",
            "maggio",
            "giugno",
            "luglio",
            "agosto",
            "settembre",
            "ottobre",
            "novembre",
            "dicembre",
        ],
        "tr" => &[
            "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül",
            "Ekim", "Kasım", "Aralık",
        ],
        "zh" => &[
            "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
        ],
        "ja" => &[
            "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
        ],
        "ko" => &[
            "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월",
        ],
        "cs" => &[
            "ledna",
            "února",
            "března",
            "dubna",
            "května",
            "června",
            "července",
            "srpna",
            "září",
            "října",
            "listopadu",
            "prosince",
        ],
        "nl" => &[
            "januari",
            "februari",
            "maart",
            "april",
            "mei",
            "juni",
            "juli",
            "augustus",
            "september",
            "oktober",
            "november",
            "december",
        ],
        "sv" => &[
            "januari",
            "februari",
            "mars",
            "april",
            "maj",
            "juni",
            "juli",
            "augusti",
            "september",
            "oktober",
            "november",
            "december",
        ],
        _ => &[
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
    }
}
