//! WorkBuddy（腾讯）的自定义模型配置：`~/.workbuddy/models.json`。
//!
//! WorkBuddy 桌面端内置 CodeBuddy 引擎，启动引擎时把 `CODEBUDDY_CONFIG_DIR` 指到
//! 自己的数据目录（默认 `~/.workbuddy`，可用 `WORKBUDDY_CONFIG_DIR` 覆盖），所以它和
//! CodeBuddy 的 `~/.codebuddy` 互不共享。文件格式：
//!
//! ```json
//! { "models": [{ "id": "...", "name": "...", "vendor": "...", "url": "...", "apiKey": "..." }],
//!   "availableModels": ["..."] }
//! ```
//!
//! 每个模型条目自带 `url` / `apiKey`，没有「供应商」这一层。CC Switch 的一个供应商展开成
//! 多条模型，条目上打 [`OWNER_FIELD`] 标记归属；没有标记的条目属于用户（或 WorkBuddy 自己
//! 的设置界面），这里只读不改。WorkBuddy 会热加载这个文件。
//!
//! 模型 `id` 在 WorkBuddy 里身兼三职：查找条目的唯一键（取第一条匹配的）、发给上游的
//! 模型名（去掉 `custom-local:` 前缀后原样发），以及模型菜单标签的后半段（自定义模型显示成
//! `name:id`，`name` 为空或与 id 相同时只显示 id）。所以同一个 id 只能属于一张卡，也没法
//! 改个 id 让两家共存；菜单上要分清是哪家，靠 `name` 写供应商名。
use crate::config::{atomic_write_private, get_home_dir};
use crate::error::AppError;
pub use crate::settings::WorkBuddyEdition;
use indexmap::IndexMap;
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

impl WorkBuddyEdition {
    pub const ALL: [Self; 2] = [Self::Cn, Self::Global];

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "global" | "ai" => Some(Self::Global),
            "cn" => Some(Self::Cn),
            _ => None,
        }
    }

    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Cn => ".workbuddy",
            Self::Global => ".workbuddy-ai",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Cn => "WorkBuddy",
            Self::Global => "WorkBuddy AI",
        }
    }

    /// 供授权中心 `ManagedAuthAccount.github_domain` 区分版本。
    pub const fn auth_domain(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy",
            Self::Global => "workbuddy-ai",
        }
    }

    pub const fn info_filename(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy-desktop.info",
            Self::Global => "workbuddy-desktop-ai.info",
        }
    }

    pub const fn logout_marker_filename(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy-desktop.info.logged-out",
            Self::Global => "workbuddy-desktop-ai.info.logged-out",
        }
    }

    /// WorkBuddy 5.13 把凭据从旧目录迁进 `<data_dir>/auth` 后留下的标记。
    pub const fn migrated_marker_filename(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy-desktop.info.migrated",
            Self::Global => "workbuddy-desktop-ai.info.migrated",
        }
    }

    /// WorkBuddy 写凭据时拿的锁（proper-lockfile 建的目录，`log-acl-guard.js` 的
    /// `resolveCredentialFileLockPath`：`.${basename}.workbuddy.lock`）。
    pub const fn lock_dirname(self) -> &'static str {
        match self {
            Self::Cn => ".workbuddy-desktop.info.workbuddy.lock",
            Self::Global => ".workbuddy-desktop-ai.info.workbuddy.lock",
        }
    }

    pub const fn observation_prefix(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy-desktop.info.",
            Self::Global => "workbuddy-desktop-ai.info.",
        }
    }

    pub const fn stash_filename(self) -> &'static str {
        match self {
            Self::Cn => "workbuddy-login-stash.json",
            Self::Global => "workbuddy-ai-login-stash.json",
        }
    }

    pub const fn mac_bundle_id(self) -> &'static str {
        match self {
            Self::Cn => "com.tencent.workbuddy.mac",
            Self::Global => "com.workbuddy.workbuddy-ai",
        }
    }

    pub const fn mac_app_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["WorkBuddy"],
            Self::Global => &["WorkBuddy AI", "WorkBuddyAI"],
        }
    }

    pub const fn mac_app_bundle_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["WorkBuddy.app"],
            Self::Global => &["WorkBuddy AI.app", "WorkBuddyAI.app"],
        }
    }

    /// Windows 任务列表里可能出现的进程名（5.12.1 起国内版主进程改名为 `WorkBuddy-app.exe`）。
    pub const fn windows_process_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["WorkBuddy.exe", "WorkBuddy-app.exe"],
            Self::Global => &[
                "WorkBuddyAI.exe",
                "WorkBuddyAI-app.exe",
                "WorkBuddy AI.exe",
                "WorkBuddy AI-app.exe",
                "WorkBuddy-AI.exe",
                "WorkBuddy-AI-app.exe",
            ],
        }
    }

    /// Windows 启动器可执行文件名。
    pub const fn windows_exe_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["WorkBuddy.exe"],
            Self::Global => &["WorkBuddyAI.exe", "WorkBuddy AI.exe"],
        }
    }

    /// Windows 默认安装目录名。
    pub const fn windows_install_dir_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["WorkBuddy"],
            Self::Global => &["WorkBuddyAI", "WorkBuddy AI"],
        }
    }

    pub const fn linux_bin_names(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["workbuddy", "workbuddy-app"],
            Self::Global => &["workbuddy-ai", "workbuddyai", "workbuddy-ai-app"],
        }
    }

    pub fn is_observation_name(self, name: &str) -> bool {
        const OBSERVATION_SUFFIX: &str = ".observation.json";
        let prefix = self.observation_prefix();
        name.len() > prefix.len() + OBSERVATION_SUFFIX.len()
            && name.starts_with(prefix)
            && name.ends_with(OBSERVATION_SUFFIX)
            && !name.contains(['/', '\\'])
            && !name.contains("..")
    }
}

/// 设备上选中的版本；没选过时按界面语言（未设置语言时按系统区域，与前端 `i18n` 一致），与前端 `workbuddyEdition` 一致。
pub fn current_edition() -> WorkBuddyEdition {
    edition_for(&crate::settings::get_settings())
}

fn edition_for_with_fallback(
    settings: &crate::settings::AppSettings,
    fallback_language: &str,
) -> WorkBuddyEdition {
    settings.workbuddy_edition.unwrap_or_else(|| {
        let language = settings.language.as_deref().unwrap_or(fallback_language);
        if language.to_ascii_lowercase().starts_with("zh") {
            WorkBuddyEdition::Cn
        } else {
            WorkBuddyEdition::Global
        }
    })
}

/// 设置里没选版本时，中文界面默认国内版，其余默认国际版。
pub fn edition_for(settings: &crate::settings::AppSettings) -> WorkBuddyEdition {
    edition_for_with_fallback(settings, crate::tray::detect_system_tray_language())
}

/// 条目归属标记：值是 CC Switch 的供应商 id。WorkBuddy 不校验未知字段，会原样保留。
pub(crate) const OWNER_FIELD: &str = "ccSwitchProviderId";

/// 供应商层面的字段，写入时复制到每个模型条目（条目自己的同名字段优先）。
const SHARED_FIELDS: [&str; 4] = ["vendor", "url", "apiKey", "api"];

/// WorkBuddy 官方登录卡（`category: "official"`）：只绑定授权中心里的一个 WorkBuddy 账号，
/// 卡片「添加」时还原那个号的登录文件（同一时间只有一张在「已添加」）。它不是自定义模型，从不写进 models.json（添加、编辑、
/// 同步、移除、删除都跳过文件）。
pub(crate) fn is_official_provider(provider: &crate::provider::Provider) -> bool {
    provider.category.as_deref() == Some("official")
}

/// WorkBuddy 的 `filePathService.sharedDataPath/auth`。国内版与国际版共享此目录，靠文件名区分。
pub(crate) fn shared_auth_dir() -> PathBuf {
    system_shared_data_dir().join("auth")
}

fn system_shared_data_dir() -> PathBuf {
    let home = get_home_dir();
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support/CodeBuddyExtension/Data/Public")
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| home.join("AppData").join("Local"))
            .join("CodeBuddyExtension")
            .join("Data")
            .join("Public")
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
            .join("CodeBuddyExtension/Data/Public")
    }
}

pub(crate) fn data_dir_for(edition: WorkBuddyEdition) -> PathBuf {
    if let Some(dir) = crate::settings::get_workbuddy_override_dir(edition) {
        return dir;
    }
    resolve_data_dir(
        &get_home_dir(),
        edition,
        explicit_data_dir(std::env::var("WORKBUDDY_CONFIG_DIR").ok().as_deref()).as_deref(),
        explicit_data_dir(std::env::var("WORKBUDDY_AI_CONFIG_DIR").ok().as_deref()).as_deref(),
    )
}

fn override_edition(path: &Path) -> WorkBuddyEdition {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(".workbuddy-ai"))
    {
        WorkBuddyEdition::Global
    } else {
        WorkBuddyEdition::Cn
    }
}

fn resolve_data_dir(
    home: &Path,
    edition: WorkBuddyEdition,
    config_override: Option<&Path>,
    ai_override: Option<&Path>,
) -> PathBuf {
    // 专用变量 WORKBUDDY_AI_CONFIG_DIR 只给国际版；WORKBUDDY_CONFIG_DIR 只在路径末段与版本匹配时生效
    // （默认/未指明时归国内版，末段为 `.workbuddy-ai` 时归国际版），保证 models.json / mcp.json / skills
    // 与该版本的凭据路径（keyblob / wbipc / account-snapshot）始终一致，避免跨版本串读。
    if edition == WorkBuddyEdition::Global {
        if let Some(path) = ai_override {
            return path.to_path_buf();
        }
    }
    if let Some(path) = config_override.filter(|path| override_edition(path) == edition) {
        return path.to_path_buf();
    }
    home.join(edition.dir_name())
}

pub(crate) fn dir_has_workbuddy_data(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    ["models.json", "mcp.json", "keyblob"]
        .iter()
        .any(|file| dir.join(file).is_file())
        || ["storage", "wbipc", "projects", "skills"]
            .iter()
            .any(|sub| dir.join(sub).is_dir())
}

pub(crate) fn data_dir() -> PathBuf {
    data_dir_for(current_edition())
}

/// 仅当用户尚未手动选择版本且本机明确只装了其中一版时返回该版本，避免非中文界面的老用户升级后
/// 因默认语言规则被误切到另一版。两版都装或都未装时返回 `None`，继续由界面语言决定。
fn detect_sole_installed_edition_with(
    cn_app: bool,
    global_app: bool,
    cn_data: bool,
    global_data: bool,
) -> Option<WorkBuddyEdition> {
    match (cn_app, global_app) {
        (true, false) => Some(WorkBuddyEdition::Cn),
        (false, true) => Some(WorkBuddyEdition::Global),
        (true, true) => None,
        (false, false) => match (cn_data, global_data) {
            (true, false) => Some(WorkBuddyEdition::Cn),
            (false, true) => Some(WorkBuddyEdition::Global),
            _ => None,
        },
    }
}

fn init_edition_with(
    app_installed: impl Fn(WorkBuddyEdition) -> bool,
    has_data: impl Fn(WorkBuddyEdition) -> bool,
) -> Option<WorkBuddyEdition> {
    let mut settings = crate::settings::get_settings();
    if settings.workbuddy_edition.is_some() {
        return None;
    }
    let cn_app = app_installed(WorkBuddyEdition::Cn);
    let global_app = app_installed(WorkBuddyEdition::Global);
    let (cn_data, global_data) = if !cn_app && !global_app {
        (
            has_data(WorkBuddyEdition::Cn),
            has_data(WorkBuddyEdition::Global),
        )
    } else {
        (false, false)
    };
    let detected = detect_sole_installed_edition_with(cn_app, global_app, cn_data, global_data)?;
    settings.workbuddy_edition = Some(detected);
    if let Err(error) = crate::settings::update_settings(settings) {
        log::warn!("保存检测到的 WorkBuddy 版本失败: {error}");
        return None;
    }
    Some(detected)
}

/// 启动时若尚未选定 WorkBuddy 版本且本机只安装了其中一版，则将其写入设置固定下来。
pub fn init_edition_from_installed() -> Option<WorkBuddyEdition> {
    init_edition_with(is_app_installed, |edition| {
        dir_has_workbuddy_data(&data_dir_for(edition))
    })
}

/// 本机已存在的所有 WorkBuddy 数据目录（国内版与国际版并存时两个都返回，供会话与用量扫描）。
pub(crate) fn all_existing_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for edition in WorkBuddyEdition::ALL {
        let dir = data_dir_for(edition);
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

#[cfg(target_os = "macos")]
fn has_mac_app(dir: &Path, edition: WorkBuddyEdition) -> bool {
    // 改名或链接到另一版的应用包不能算作当前版本。签名和版本号由官方安装检测另行核验。
    edition.mac_app_bundle_names().iter().any(|name| {
        let Ok(info) = plist::Value::from_file(dir.join(name).join("Contents/Info.plist")) else {
            return false;
        };
        info.as_dictionary()
            .and_then(|dict| dict.get("CFBundleIdentifier"))
            .and_then(plist::Value::as_string)
            == Some(edition.mac_bundle_id())
    })
}

/// 检测指定版本的 WorkBuddy 桌面端是否已安装（仅本地文件/注册表检查，不启动子进程）。
pub(crate) fn is_app_installed(edition: WorkBuddyEdition) -> bool {
    #[cfg(target_os = "macos")]
    {
        has_mac_app(Path::new("/Applications"), edition)
            || has_mac_app(&get_home_dir().join("Applications"), edition)
    }
    #[cfg(windows)]
    {
        find_windows_exe(edition).is_some()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        find_linux_bin(edition).is_some()
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn find_linux_bin(edition: WorkBuddyEdition) -> Option<PathBuf> {
    let home = get_home_dir();
    for name in edition.linux_bin_names() {
        for dir in [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/WorkBuddy"),
            PathBuf::from("/opt/WorkBuddyAI"),
            home.join(".local/bin"),
        ] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone)]
pub(crate) struct WindowsUninstallEntry {
    pub display_icon: Option<String>,
    pub install_location: Option<String>,
    pub uninstall_string: Option<String>,
}

/// 按 Windows 卸载项 `DisplayName` 判断归属版本：先识别国际版（WorkBuddy AI / WorkBuddyAI），
/// 再识别国内版（WorkBuddy / WorkBuddy 5.x），避免把国际版或第三方扩展误判为国内版。
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn classify_windows_display_name(name: &str) -> Option<WorkBuddyEdition> {
    let lower = name.trim().to_ascii_lowercase();
    let is_version_or_desktop = |rest: &str| {
        let rest = rest.trim();
        let rest = match rest.strip_prefix("desktop") {
            Some(tail) if tail.is_empty() || tail.starts_with([' ', '(']) => tail.trim_start(),
            _ => rest,
        };
        if rest.is_empty() || rest.starts_with('(') {
            return true;
        }
        let version = rest.strip_prefix('v').unwrap_or(rest);
        version.starts_with(|c: char| c.is_ascii_digit())
    };
    for prefix in ["workbuddy ai", "workbuddyai", "workbuddy-ai"] {
        if lower == prefix {
            return Some(WorkBuddyEdition::Global);
        }
        if let Some(rest) = lower.strip_prefix(prefix) {
            if let Some(tail) = rest.strip_prefix([' ', '-']) {
                if is_version_or_desktop(tail) {
                    return Some(WorkBuddyEdition::Global);
                }
            }
        }
    }
    if lower == "workbuddy" {
        return Some(WorkBuddyEdition::Cn);
    }
    if let Some(rest) = lower.strip_prefix("workbuddy") {
        if let Some(tail) = rest.strip_prefix([' ', '-']) {
            if is_version_or_desktop(tail) {
                return Some(WorkBuddyEdition::Cn);
            }
        }
    }
    None
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn strip_wrapping_quotes(raw: &str) -> &str {
    raw.trim().trim_matches('"').trim()
}

/// 按 Windows 路径分隔符（`\` 与 `/`）拆分父目录与文件名，确保注册表解析与单测在
/// macOS / Linux 下行为一致（Unix 的 `std::path::Path` 不将 `\` 视为分隔符）。
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn split_windows_path(path: &str) -> (Option<&str>, &str) {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(idx) => {
            let parent = &trimmed[..idx];
            let name = &trimmed[idx + 1..];
            let parent = if parent.is_empty() {
                None
            } else if parent.ends_with(':') {
                Some(&trimmed[..=idx])
            } else {
                Some(parent)
            };
            (parent, name)
        }
        None => (None, trimmed),
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn parse_windows_display_icon_exe(
    raw: &str,
    edition: WorkBuddyEdition,
) -> Option<PathBuf> {
    let trimmed = strip_wrapping_quotes(raw);
    let path_str = match trimmed.rsplit_once(',') {
        Some((head, idx))
            if !idx.is_empty()
                && idx
                    .trim()
                    .trim_start_matches('-')
                    .chars()
                    .all(|c| c.is_ascii_digit()) =>
        {
            strip_wrapping_quotes(head)
        }
        _ => trimmed,
    };
    if path_str.is_empty() {
        return None;
    }
    let (_, file_name) = split_windows_path(path_str);
    let matches_edition = edition
        .windows_process_names()
        .iter()
        .any(|expected| file_name.eq_ignore_ascii_case(expected));
    matches_edition.then(|| PathBuf::from(path_str))
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn parse_windows_uninstall_dir(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let exe_str = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split_once('"')?.0
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        &trimmed[..idx + 4]
    } else {
        trimmed.split_whitespace().next()?
    };
    split_windows_path(exe_str).0.map(PathBuf::from)
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn windows_exe_candidates_from_registry(
    entry: &WindowsUninstallEntry,
    edition: WorkBuddyEdition,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    };
    let icon_exe = entry
        .display_icon
        .as_deref()
        .and_then(|raw| parse_windows_display_icon_exe(raw, edition));
    let icon_parent = icon_exe
        .as_ref()
        .and_then(|path| path.to_str())
        .and_then(|s| split_windows_path(s).0)
        .map(PathBuf::from);
    let install_dir = entry
        .install_location
        .as_deref()
        .map(strip_wrapping_quotes)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let uninstall_dir = entry
        .uninstall_string
        .as_deref()
        .and_then(parse_windows_uninstall_dir);

    // 先找顶层启动器（如 WorkBuddy.exe / WorkBuddyAI.exe），再退回 DisplayIcon 指向的版本化主进程（如 versions\5.12.1\WorkBuddy-app.exe）。
    for dir in [&icon_parent, &install_dir, &uninstall_dir]
        .into_iter()
        .flatten()
    {
        for exe in edition.windows_exe_names() {
            push_unique(dir.join(exe));
        }
    }
    if let Some(icon_exe) = icon_exe {
        push_unique(icon_exe);
    }
    for dir in [&install_dir, &uninstall_dir].into_iter().flatten() {
        for exe in edition.windows_process_names() {
            push_unique(dir.join(exe));
        }
    }
    candidates
}

#[cfg(windows)]
fn read_windows_uninstall_entries(edition: WorkBuddyEdition) -> Vec<WindowsUninstallEntry> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let roots = [
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];
    let mut entries = Vec::new();
    for (hive, subkey) in roots {
        let Ok(parent) = RegKey::predef(hive).open_subkey(subkey) else {
            continue;
        };
        for name in parent.enum_keys().flatten() {
            let Ok(item) = parent.open_subkey(&name) else {
                continue;
            };
            let Ok(display_name) = item.get_value::<String, _>("DisplayName") else {
                continue;
            };
            if classify_windows_display_name(&display_name) != Some(edition) {
                continue;
            }
            entries.push(WindowsUninstallEntry {
                display_icon: item.get_value::<String, _>("DisplayIcon").ok(),
                install_location: item.get_value::<String, _>("InstallLocation").ok(),
                uninstall_string: item.get_value::<String, _>("UninstallString").ok(),
            });
        }
    }
    entries
}

#[cfg(windows)]
fn read_windows_app_paths(edition: WorkBuddyEdition) -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let mut paths = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for exe in edition.windows_exe_names() {
            let subkey = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
            let Ok(key) = RegKey::predef(hive).open_subkey(&subkey) else {
                continue;
            };
            let Ok(raw) = key.get_value::<String, _>("") else {
                continue;
            };
            let trimmed = strip_wrapping_quotes(&raw);
            if !trimmed.is_empty() {
                paths.push(PathBuf::from(trimmed));
            }
        }
    }
    paths
}

#[cfg(windows)]
pub(crate) fn find_windows_exe(edition: WorkBuddyEdition) -> Option<PathBuf> {
    for entry in read_windows_uninstall_entries(edition) {
        for candidate in windows_exe_candidates_from_registry(&entry, edition) {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    for candidate in read_windows_app_paths(edition) {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(local).join("Programs"));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(pf));
    }
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(pf86));
    }
    for root in roots {
        for dir_name in edition.windows_install_dir_names() {
            for exe_name in edition.windows_exe_names() {
                let candidate = root.join(dir_name).join(exe_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn explicit_data_dir(value: Option<&str>) -> Option<PathBuf> {
    value
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn config_path_for(edition: WorkBuddyEdition) -> PathBuf {
    data_dir_for(edition).join("models.json")
}

pub(crate) fn config_path() -> PathBuf {
    config_path_for(current_edition())
}

/// 读出整个文件；不存在或为空（WorkBuddy 首启会建一个 0 字节文件）都当作空对象。
/// 顶层是数组的旧写法也接受（WorkBuddy 同样接受），写回时统一成对象。
fn read(path: &Path) -> Result<Map<String, Value>, AppError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(AppError::io(path, e)),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text).map_err(|e| AppError::json(path, e))? {
        Value::Object(map) => Ok(map),
        Value::Array(models) => {
            let mut map = Map::new();
            map.insert("models".into(), Value::Array(models));
            Ok(map)
        }
        Value::Null => Ok(Map::new()),
        _ => Err(AppError::Config(
            "WorkBuddy models.json must be a JSON object".into(),
        )),
    }
}

fn models_of(document: &Map<String, Value>) -> Result<&[Value], AppError> {
    match document.get("models") {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(models)) => Ok(models),
        Some(_) => Err(AppError::Config(
            "WorkBuddy models.json \"models\" must be an array".into(),
        )),
    }
}

fn owner_of(model: &Value) -> Option<&str> {
    model.get(OWNER_FIELD).and_then(Value::as_str)
}

fn model_id(model: &Value) -> Option<&str> {
    model
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

/// 按归属标记把条目还原成 CC Switch 的供应商配置：共享字段取第一条的值，
/// 每条模型只留自己的字段。
pub(crate) fn get_providers() -> Result<IndexMap<String, Value>, AppError> {
    providers_at(&config_path())
}

fn providers_at(path: &Path) -> Result<IndexMap<String, Value>, AppError> {
    let document = read(path)?;
    let mut grouped: IndexMap<String, Vec<Map<String, Value>>> = IndexMap::new();
    for model in models_of(&document)? {
        let (Some(owner), Some(object)) = (owner_of(model), model.as_object()) else {
            continue;
        };
        grouped
            .entry(owner.to_string())
            .or_default()
            .push(object.clone());
    }
    Ok(grouped
        .into_iter()
        .map(|(id, entries)| {
            let mut config = Map::new();
            for field in SHARED_FIELDS {
                if let Some(value) = entries.iter().find_map(|entry| entry.get(field)) {
                    config.insert(field.into(), value.clone());
                }
            }
            let models = entries
                .into_iter()
                .map(|mut entry| {
                    entry.remove(OWNER_FIELD);
                    // 写入时补的名字（= 厂商标签）不读回，改厂商标签后跟着变。
                    if entry.contains_key("name") && entry.get("name") == entry.get("vendor") {
                        entry.remove("name");
                    }
                    for field in SHARED_FIELDS {
                        if entry.get(field) == config.get(field) {
                            entry.remove(field);
                        }
                    }
                    Value::Object(entry)
                })
                .collect();
            config.insert("models".into(), Value::Array(models));
            (id, Value::Object(config))
        })
        .collect())
}

pub(crate) fn validate_provider(config: &Value) -> Result<(), AppError> {
    let Some(models) = config.get("models").and_then(Value::as_array) else {
        return Err(AppError::InvalidInput(
            "Add at least one WorkBuddy model".into(),
        ));
    };
    if models.is_empty() {
        return Err(AppError::InvalidInput(
            "Add at least one WorkBuddy model".into(),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for model in models {
        let Some(id) = model_id(model) else {
            return Err(AppError::InvalidInput(
                "Every WorkBuddy model needs a model ID".into(),
            ));
        };
        if !seen.insert(id) {
            return Err(AppError::InvalidInput(format!(
                "Duplicate WorkBuddy model ID '{id}'"
            )));
        }
        let url = model
            .get("url")
            .or_else(|| config.get("url"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        // `${VAR}` 形式由 WorkBuddy 启动时展开，这里放行。
        if !url.contains("${")
            && !url::Url::parse(url).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
            })
        {
            return Err(AppError::InvalidInput(
                "Enter a valid WorkBuddy endpoint URL".into(),
            ));
        }
    }
    Ok(())
}

/// 供应商配置展开成写进 models.json 的条目。
fn expand_entries(id: &str, config: &Value) -> Vec<Value> {
    let models = config
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    models
        .into_iter()
        .filter_map(|model| {
            let Value::Object(model) = model else {
                return None;
            };
            let mut entry = Map::new();
            // id 放最前面，方便用户手看文件。
            if let Some(model_id) = model.get("id") {
                entry.insert("id".into(), model_id.clone());
            }
            for (key, value) in &model {
                if key != "id" && key != OWNER_FIELD {
                    entry.insert(key.clone(), value.clone());
                }
            }
            for field in SHARED_FIELDS {
                if entry.contains_key(field) {
                    continue;
                }
                if let Some(value) = config.get(field).filter(|value| !is_blank(value)) {
                    entry.insert(field.into(), value.clone());
                }
            }
            // 没起名字的模型用厂商标签当名字，WorkBuddy 菜单显示成「厂商:模型 ID」，
            // 不再是「模型名:模型 ID」两遍同一个模型。
            if entry.get("name").is_none_or(is_blank) {
                match entry
                    .get("vendor")
                    .filter(|value| !is_blank(value))
                    .cloned()
                {
                    Some(vendor) => {
                        entry.insert("name".into(), vendor);
                    }
                    None => {
                        entry.remove("name");
                    }
                }
            }
            entry.insert(OWNER_FIELD.into(), Value::String(id.to_string()));
            Some(Value::Object(entry))
        })
        .collect()
}

fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

/// 替换（`Some`）或移除（`None`）一个供应商的全部条目，其余条目和顶层字段原样保留。
fn update(path: &Path, id: &str, config: Option<&Value>) -> Result<(), AppError> {
    let mut document = read(path)?;
    let existing = models_of(&document)?.to_vec();
    let existing_len = existing.len();
    let removed_ids: Vec<String> = existing
        .iter()
        .filter(|model| owner_of(model) == Some(id))
        .filter_map(|model| model_id(model).map(str::to_string))
        .collect();
    let mut kept: Vec<Value> = existing
        .into_iter()
        .filter(|model| owner_of(model) != Some(id))
        .collect();

    let new_entries = config.map(|config| expand_entries(id, config));
    let new_ids: Vec<String> = new_entries
        .iter()
        .flatten()
        .filter_map(|model| model_id(model).map(str::to_string))
        .collect();

    if config.is_none() && kept.len() == existing_len {
        return Ok(());
    }

    // 同一个模型 id 在 WorkBuddy 里只能有一条；别人的条目（用户自己的或别的供应商的）不覆盖。
    if let Some(conflict) = kept
        .iter()
        .filter_map(model_id)
        .find(|existing| new_ids.iter().any(|id| id == existing))
    {
        return Err(AppError::localized(
            "workbuddy.model.duplicate",
            format!("WorkBuddy 暂时不支持同一个模型添加多次，模型「{conflict}」已在别的卡里"),
            format!(
                "WorkBuddy doesn't support adding the same model more than once yet; \
                 model '{conflict}' is already in another card"
            ),
        ));
    }

    if let Some(entries) = new_entries {
        kept.extend(entries);
    }
    document.insert("models".into(), Value::Array(kept));

    // availableModels 为空或不存在时 WorkBuddy 显示全部模型，这时不去创建它（创建了反而会
    // 把内置模型藏起来）；已经有白名单时，把新模型加进去、把撤下的模型移出去。
    if let Some(Value::Array(available)) = document.get_mut("availableModels") {
        if !available.is_empty() {
            available.retain(|value| {
                value.as_str().is_none_or(|model| {
                    !removed_ids.iter().any(|id| id == model)
                        || new_ids.iter().any(|id| id == model)
                })
            });
            for model in &new_ids {
                if !available.iter().any(|value| value.as_str() == Some(model)) {
                    available.push(Value::String(model.clone()));
                }
            }
        }
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
    }
    let json = serde_json::to_string_pretty(&Value::Object(document))
        .map_err(|e| AppError::JsonSerialize { source: e })?;
    atomic_write_private(path, format!("{json}\n").as_bytes())
}

/// models.json 里的一个模型 id 和它的归属（CC Switch 供应商 id；`None` 是用户自己加的）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WorkBuddyModelOwner {
    pub id: String,
    pub owner: Option<String>,
}

/// 列出 models.json 里已有的模型 id 及归属，添加 / 编辑表单据此避开被占用的 id。
pub(crate) fn model_owners() -> Result<Vec<WorkBuddyModelOwner>, AppError> {
    model_owners_at(&config_path())
}

fn model_owners_at(path: &Path) -> Result<Vec<WorkBuddyModelOwner>, AppError> {
    let document = read(path)?;
    Ok(models_of(&document)?
        .iter()
        .filter_map(|model| {
            Some(WorkBuddyModelOwner {
                id: model_id(model)?.to_string(),
                owner: owner_of(model).map(str::to_string),
            })
        })
        .collect())
}

pub(crate) fn set_provider(id: &str, config: &Value) -> Result<(), AppError> {
    validate_provider(config)?;
    update(&config_path(), id, Some(config))
}

pub(crate) fn remove_provider(id: &str) -> Result<(), AppError> {
    let path = config_path();
    if !path.exists() {
        return Ok(());
    }
    update(&path, id, None)
}

/// 删除供应商时清理两个版本的 models.json（跨版本共用卡片，切到另一版再删也要清掉原版里的 Key）。
pub(crate) fn remove_provider_from_all_editions(id: &str) -> Result<(), AppError> {
    let mut paths = Vec::new();
    for edition in WorkBuddyEdition::ALL {
        let path = config_path_for(edition);
        if path.exists() && !paths.contains(&path) {
            paths.push(path);
        }
    }
    // 先校验所有文件可读可解析，再写入，避免删完一个才发现另一个损坏导致半删。
    for path in &paths {
        let _ = models_of(&read(path)?)?;
    }
    for path in &paths {
        update(path, id, None)?;
    }
    Ok(())
}
