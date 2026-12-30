<div align="center">
    <a href="https://www.youtube.com/@avencores/" target="_blank">
      <img src="https://github.com/user-attachments/assets/338bcd74-e3c3-4700-87ab-7985058bd17e" alt="YouTube" height="40">
    </a>
    <a href="https://t.me/avencoresyt" target="_blank">
      <img src="https://github.com/user-attachments/assets/939f8beb-a49a-48cf-89b9-d610ee5c4b26" alt="Telegram" height="40">
    </a>
    <a href="https://vk.ru/avencoresreuploads" target="_blank">
      <img src="https://github.com/user-attachments/assets/dc109dda-9045-4a06-95a5-3399f0e21dc4" alt="VK" height="40">
    </a>
    <a href="https://dzen.ru/avencores" target="_blank">
      <img src="https://github.com/user-attachments/assets/bd55f5cf-963c-4eb8-9029-7b80c8c11411" alt="Dzen" height="40">
    </a>
</div>

<h1 align="center">Goida AI Unlocker</h1>
<p align="center">
  Кроссплатформенная утилита для Windows, Linux и macOS, позволяющая <b>в один клик разблокировать популярные сервисы</b> двумя способами: обновлением файла <code>hosts</code> или сменой системных DNS-серверов. Приложение написано на Rust с интерфейсом на GPUI. Доступны светлая и тёмная темы, встроенный редактор hosts, менеджер резервных копий и локализация на 18 языков.
</p>

> **Важно:** программа не обходит прямые блокировки РКН на сетевом уровне. Если конкретный сервис заблокирован РКН по IP / SNI / TLS или иным способом, без дополнительных средств (VPN, прокси, zapret, byebyedpi и т.п.) он работать не будет.

<p align="center">
  <a href="https://rust-lang.org"><img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" alt="GPL-3.0 License"></a>
  <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/tags"><img src="https://img.shields.io/gitlab/v/tag/avencores/Goida-AI-Unlocker?style=for-the-badge" alt="Latest GitLab tag"></a>
  <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/starrers"><img src="https://img.shields.io/gitlab/stars/avencores/Goida-AI-Unlocker?style=for-the-badge" alt="GitLab stars"></a>
  <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/forks"><img src="https://img.shields.io/gitlab/forks/avencores/Goida-AI-Unlocker?style=for-the-badge" alt="GitLab forks"></a>
  <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/merge_requests"><img src="https://img.shields.io/gitlab/merge-requests/open/avencores/Goida-AI-Unlocker?style=for-the-badge" alt="Open GitLab merge requests"></a>
  <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/work_items?type=ISSUE"><img src="https://img.shields.io/gitlab/issues/open/avencores/Goida-AI-Unlocker?style=for-the-badge" alt="Open GitLab issues"></a>
</p>

---

# 🎦 Видео гайд по установке и использованию 

<p align="center">
    <img src="https://i.ibb.co/FbYYJzn9/Rounded-Rectangle.png" alt="Видео гайд по установке" width="1280" />
</p>

<div align="center">

[**Смотреть на YouTube**](https://youtu.be/UWWJa56T3uI)  

[**Смотреть на Dzen**](https://dzen.ru/video/watch/6a8d625a755f962adf216e8d)  

[**Смотреть на VK Video**](https://vkvideo.ru/video-234234162_456239113)

[**Смотреть в Telegram**](https://t.me/avencoreschat/573498)

</div>

---

## 📸 Скриншот интерфейса
<div align="center">
  <img alt="Goida AI Unlocker — главная страница" src="docs/home.png" />
</div>

---

## 🌟 Основные возможности

* 🔓 Разблокировка более 60 AI-сервисов, соцсетей, игровых и музыкальных платформ (полный список ниже).
* 🔀 Два механизма разблокировки на выбор:
  * **Hosts** — скачивание готового файла hosts из репозиториев <a href="https://github.com/ImMALWARE/dns.malw.link">dns.malw.link</a> (основной) и <a href="https://github.com/Internet-Helper/GeoHideDNS">GeoHideDNS</a> (резервный).
  * **DNS** — смена системных DNS-серверов на три провайдера на выбор: <a href="https://xbox-dns.ru">Xbox DNS</a>, <a href="https://dns.geohide.ru">GeoHide DNS</a> и <a href="https://info.dns.malw.link">dns.malw.link</a>. Оригинальные настройки сохраняются и восстанавливаются при удалении.
* 🗂️ Автоматическое создание резервной копии перед каждой операцией; встроенный просмотрщик бэкапов.
* ✏️ Встроенный редактор файла <code>hosts</code> с подсветкой и сохранением прямо из приложения.
* 🎨 Поддержка тёмной/светлой темы — определяется по системным настройкам или переключается вручную с плавной анимацией.
* 🖥️ Адаптивное масштабирование под большие разрешения экрана (2K/4K): окно, шрифты, иконки и отступы автоматически увеличиваются, кнопка настроек в главном окне позволяет выбрать масштаб вручную («Авто», 100–200%; также переменная окружения <code>GOIDA_UI_SCALE</code>). Масштаб всегда ограничивается так, чтобы окно помещалось на экране, — переключатель остаётся доступен.
* 🌍 Мультиязычный интерфейс: 18 языков с автоопределением по системной локали.
* 📈 Автоматическая проверка актуальности файла <code>hosts</code> и статуса установки DNS с предложением обновить обход блокировок одним кликом.
* 🚿 После установки, обновления или удаления обхода автоматически очищается DNS-кэш для применения изменений без перезагрузки.
* 🔄 Приложение проверяет обновления на [SourceForge](https://sourceforge.net/projects/goida-ai-unlocker/files/) при запуске и по кнопке.
* ⚡️ Работа без сторонних VPN/прокси.
* 🔒 Для записи системного файла Hosts программа запрашивает разрешение через UAC, pkexec или osascript. Если резервную копию создать не удалось, запись отменяется.

---

## 🚀 Быстрый старт

### 1. Готовые сборки

1. Откройте папку последней версии на [SourceForge](https://sourceforge.net/projects/goida-ai-unlocker/files/).
2. Скачайте файл для вашей платформы:
   - **Windows x64** — <code>Goida_AI_Unlocker_Windows.exe</code>
   - **Windows ARM64** — <code>Goida_AI_Unlocker_Windows_ARM64.exe</code>
   - **Linux x64** — <code>Goida_AI_Unlocker_Linux</code>
   - **Linux ARM64** — <code>Goida_AI_Unlocker_Linux_ARM64</code>
   - **macOS Intel** — <code>Goida_AI_Unlocker_macOS_x86_64.app</code>
   - **macOS Apple Silicon** — <code>Goida_AI_Unlocker_macOS_arm64.app</code>
3. Запустите приложение, выберите механизм (Hosts или DNS) и нажмите «Установить обход блокировок». Для изменения сетевых настроек требуются соответствующие права в системе.

### 2. Запуск из исходников

```bash
git clone https://gitlab.com/avencores/Goida-AI-Unlocker.git
cd Goida-AI-Unlocker
cargo run --locked
```

Требования:
* Актуальная стабильная версия [Rust и Cargo](https://rustup.rs/).
* Windows: Rust с инструментарием MSVC для своей архитектуры, Visual Studio Build Tools с компонентами C++ и Windows SDK. Для `build.bat` достаточно CMD или PowerShell.
* macOS: Xcode и инструменты командной строки. Скрипт создаёт `.app` с локальной подписью без нотариального заверения Apple.
* Linux: X11 или Wayland, драйвер с поддержкой Vulkan. Пример установки библиотек для Ubuntu 24.04:

```bash
sudo apt install build-essential clang cmake pkg-config libfontconfig1-dev \
  libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev \
  libxcb-xkb-dev libxcb-randr0-dev libxcb-xinput-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libvulkan-dev libssl-dev libasound2-dev libdbus-1-dev
```

---

## 🛠️ Сборка собственного бинарника

**Windows:** запустите `build.bat` двойным щелчком или из корня проекта в PowerShell / CMD:

```powershell
.\build.bat
```

Результат: `dist\Goida_AI_Unlocker_Windows.exe` для x64 или `dist\Goida_AI_Unlocker_Windows_ARM64.exe` для ARM64. Если сборка завершилась ошибкой, запустите команду в терминале, чтобы увидеть сообщение.

**Linux и macOS**, а также Windows с Git Bash:

```bash
bash build.sh
```

Оба скрипта определяют платформу по полю `host` из `rustc -vV`, выполняют `cargo build --release --locked` и помещают приложение со встроенными ресурсами и переводами в `dist/`. Один запуск собирает версию для текущей платформы.

> 💡 Также доступен GitHub Actions workflow (<code>.github/workflows/build.yml</code>) для автоматической сборки под все платформы (matrix из 6 джоб: запускается вручную через <code>workflow_dispatch</code>, а также по тегам <code>V*</code> и релизам).

---

## 🧩 Как это работает

### Механизм Hosts

1. Приложение скачивает актуальный файл <code>hosts</code> из выбранного репозитория (<a href="https://github.com/ImMALWARE/dns.malw.link">dns.malw.link</a> или <a href="https://github.com/Internet-Helper/GeoHideDNS">GeoHideDNS</a>).
2. Создаёт резервную копию текущего системного <code>hosts</code> в <code>~/.goida-ai-unlocker/hosts-backups/</code>.
3. Заменяет системный файл (<code>C:\Windows\System32\drivers\etc\hosts</code> / <code>/etc/hosts</code>) с верификацией результата.
4. Очищает DNS-кэш для немедленного применения изменений.
5. При удалении обхода можно восстановить последнюю чистую копию или записать стандартный <code>hosts</code>. Если подходящей копии нет, программа использует стандартный файл.

### Механизм DNS

1. Приложение определяет активные сетевые интерфейсы (виртуальные адаптеры VMware/VirtualBox/Hyper-V исключаются автоматически).
2. Сохраняет настройки DNS каждого интерфейса в <code>~/.goida-ai-unlocker/settings.json</code>. На Linux сохраняется список действующих адресов DNS, включая адреса, полученные по DHCP.
3. Прописывает DNS-серверы выбранного провайдера через <code>Set-DnsClientServerAddress</code> / <code>netsh</code> (Windows), <code>networksetup</code> (macOS) или <code>resolvectl</code> / <code>nmcli</code> (Linux).
4. Очищает DNS-кэш для немедленного применения изменений.
5. При удалении обхода программа возвращает сохранённые адреса активных интерфейсов или сбрасывает DNS в автоматический режим, если адресов не было. Данные отключённых интерфейсов сохраняются до следующего восстановления. На Linux изменения действуют до переподключения интерфейса.

> ⚠️ Изменение <code>hosts</code> или системных DNS может повлиять на работу некоторых корпоративных VPN/прокси. Если возникнут проблемы — воспользуйтесь кнопкой «Удалить обход блокировок», чтобы вернуть исходные настройки.

---

## 🌍 Разблокируемые сервисы

### 📱 Социальные сети и мессенджеры
* Instagram (включая CDN и E2EE чаты) • TikTok • Truth Social • Twitch • Patreon

### 🧠 ИИ и ассистенты
* **OpenAI:** ChatGPT, Sora, Operator, API, CDN (oaistatic, oaiusercontent)
* **Anthropic:** Claude (API, Console)
* **X.AI:** Grok
* **Google:** Gemini, AI Studio, Generative Language API, NotebookLM, Jules, Stitch, AI Test Kitchen
* **Microsoft:** Copilot, Bing (Sydney, Edge Services)
* **Разработка:** GitHub Copilot, JetBrains AI, Codeium (Windsurf), Trae.ai, Manus
* **Инструменты:** ElevenLabs (API, Reader), DeepL (API, Write, Voice)

### 🎮 Игры и гейминг
* **Supercell:** Clash Royale, Clash of Clans, Brawl Stars, Squad Busters, mo.co, Supercell ID / Store
* **Microsoft / Xbox:** Xbox Auth, Xbox Cloud Gaming (xGPU) • Microsoft Rewards
* **Другое:** Parsec (Cloud Gaming) • OpenBitTorrent (Tracker)

### 🎵 Музыка
* Spotify (включая API, Dealer, CDN) • Tidal • Deezer

### 🧩 Разработка и создание контента
* GitHub API • JetBrains (Datalore, Plugins, Downloads, Account) • Linear • Canva • Framer • Autodesk • NVIDIA Developer • Guided Hacking • Tria.ge (Malware Analysis)

### ☁️ Сервисы и веб-платформы
* Tailscale • Notion • Weather.com • Internet Archive • Qwant • Imgur • Intel • Dell • Broadcom • Elgato • Dyson • Rutor • ntc.party • OneTrust (Geolocation/Consent)

### ⌚️ Здоровье
* Fitbit (Google)

### 💳 Платежи и финтех
* Square / Squareup • Pump.fun

---

## 🚫 Блокировка угроз, рекламы и скама (Правила `0.0.0.0`)
Огромный массив доменов перенаправляется на `0.0.0.0` для защиты пользователя. Вот основные категории блокируемых угроз:

### 🛑 Рекламные сети, аналитика и трекеры
* **Мобильная и веб-аналитика:** Appsflyer, Adjust, Branch, Swrve, Amplitude, Mixpanel, CleverTap, Airship.
* **Рекламные биржи и сети:** Criteo, Taboola, Outbrain, AdColony, DoubleClick, Unity Ads, IronSource, Vungle.
* **Телеметрия:** Сборщики данных смарт-ТВ, браузеров и мобильных приложений.

### 🕵️ IP-логгеры и деанонимизаторы
* Сервисы для скрытого перехвата IP-адреса и сбора данных: `iplogger.*`, `grabify.*`, `blasze.tk`, `gyazo.*` и тысячи их зеркал.

### 💀 Скримеры и шок-контент
* Классические шок-сайты и треш-контент: `2girls1cup.ws`, `1man1jar.org`, `goatse.*`, `tubgirl.*`, `lemonparty.org`, `meatspin` и т.д.

### 💸 Массовый крипто-скам и фейковые ИИ-трейдеры
* **Фальшивые платформы:** Блокируются **сотни** доменов, маскирующихся под легальные инвестиции и ИИ-трейдинг.
* **Паттерны скама:** `immediate-*`, `bitcoin-*`, `quantum-*`, `yuan-*`, `oil-profit`, `trade-*`, `bit-*`, `crypto-*` (например, *Immediate Edge, Quantum AI, Yuan Pay Group, Bitcoin Code, Oil Zero*).

### 🎣 Фишинг и поддельные панели входа
* **Корпоративный фишинг:** Фейковые страницы авторизации Webmail, Zimbra, cPanel, Outlook.
* **Соцсети:** Клонированные страницы входа Facebook, Instagram, TikTok.
* **Мошеннические ссылки:** Поддельные уведомления о доставке (Colissimo, DHL), "проверках безопасности" и компрометации аккаунтов.

### 🛒 Скам-маркетплейсы и фейковые магазины
* **Платформы объявлений:** Фишинговые зеркала Vinted, OLX, Allegro, eBay.
* **Бронирования:** Фейковые копии Booking, Airbnb (ссылки на "верификацию" и "возврат средств").
* **Фейковые бренды:** Магазины-клон, продающие контрафакт или крадущие данные карт (PEPCO, Super-Pharm, Wittchen, Ochnik, Nike, Skechers, Jysk, Thursday Boots).

### 🏴‍☠️ Опасные пиратские стриминги
* Зараженные и фишинговые сайты "бесплатного" кино и сериалов: `zalukaj`, `cda-vod`, `filman`, `efilmy`, `vodplay`, `ekino`, `kinoman` и сотни связанных с ними поддоменов-сателлитов.

### 🎰 Онлайн-казино, ставки и фейковые "раздачи"
* Vulkan Vegas, Ice Casino, GGBet, National Casino и тысячи их партнерских "зеркал".
* Фейковые опросы, "выигрыши" iPhone/Samsung, генераторы кодов и сайты из серии "заработок в сети".

### 🦠 Вредоносное ПО (Malware) и Adware
* Фейковые антивирусы, "очистители реестра" (Registry Cleaners), пиратский софт с троянами, загрузчики майнеров (CoinHive и аналоги) и рекламное ПО (Adware).

---

## 🌍 Поддерживаемые языки

Интерфейс переведён на 18 языков. Язык определяется автоматически по системной локали, но может быть изменён вручную через всплывающее меню:

Русский · English · Deutsch · Українська · Беларуская · Қазақша · Français · Polski · Español · Português · Italiano · Türkçe · 中文 · 日本語 · 한국어 · Čeština · Nederlands · Svenska

---

## 📁 Структура проекта

```
├── Cargo.toml / Cargo.lock  # Версия приложения и зависимости Rust
├── build.bat                # Сборка Windows x64 / ARM64 в CMD или PowerShell
├── build.sh                 # Сборка и упаковка через Bash
├── build.rs                 # Иконка и метаданные Windows
├── assets/                  # Иконки и translations.json
└── src/
    ├── main.rs              # Инициализация и запуск GPUI
    ├── app/
    │   ├── mod.rs           # Состояние главного окна и навигация
    │   ├── pages/           # Главная страница, редактор Hosts, бэкапы и диалоги
    │   ├── popups.rs        # Меню настроек
    │   └── worker.rs        # Фоновые операции Hosts и DNS
    ├── core/                # Константы, настройки, локализация и журнал
    ├── platform/            # Системные команды, права и блокировка второго экземпляра
    ├── services/
    │   ├── hosts.rs         # Чтение, запись и резервные копии Hosts
    │   ├── dns.rs           # Сетевые интерфейсы и DNS
    │   ├── http_client.rs   # HTTPS и DNS-over-HTTPS
    │   └── updates.rs       # Проверка версий приложения
    └── ui/                  # Компоненты GPUI, ресурсы, темы и масштабирование
```

### Как добавлять функциональность

* **Страница:** создайте файл в `src/app/pages/`, подключите его в `pages/mod.rs` и добавьте вариант в `PageKind` в `src/app/mod.rs`. Повторно используемые элементы интерфейса разместите в `src/ui/` и экспортируйте через `ui/mod.rs`.
* **Сервис:** добавьте модуль в `src/services/` и объявите его в `services/mod.rs`. Сервисы не зависят от GPUI. Для длительных операций используйте `Operation` в `src/app/worker.rs` и `spawn_worker` в `src/app/mod.rs`.
* **Тесты:** размещайте рядом с кодом модуля. Например, `cargo test --locked services::hosts` проверяет работу с Hosts на временных файлах. Для проверки всего проекта: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`.

---

## 💬 Вклад и обратная связь
* Нашли новую заблокированную площадку? Открывайте <a href="https://gitlab.com/avencores/Goida-AI-Unlocker/-/issues/new">issue</a> или отправляйте merge request.
* Ошибка или неожиданное поведение? Пожалуйста, оформите подробный баг-репорт.
* Буду рад вашим идеям и предложениям!

---

## 📜 Лицензия
Данный проект распространяется под лицензией GPL-3.0 — подробности см. в файле [LICENSE](LICENSE).

---
# 💰 Поддержать автора
+ **SBER**: `2202 2050 1464 4675`
+ **USDT (TRC20)**: `TCcDWRKnafRAjZqzgYYn3ii28RXj2ZpuEA`
+ **USDT (BEP20)**: `0xE1b106D67F986c5367BfC7F83AaC54E8b7259a9b`
