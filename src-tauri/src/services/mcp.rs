use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

use crate::app_config::{AppType, McpServer, MultiAppConfig};
use crate::error::AppError;
use crate::mcp;
use crate::store::AppState;

/// 一个还没纳入 CC Switch 的本机 MCP：名字和在哪些应用里找到。连接定义和凭据留在原生文件里，不传给页面。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmanagedMcpServer {
    pub id: String,
    pub apps: Vec<String>,
}

/// 只读发现的结果：按名字排序的未纳管条目，以及读失败的应用
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpDiscoveryResult {
    pub servers: Vec<UnmanagedMcpServer>,
    pub failed_apps: Vec<String>,
}

const MCP_IMPORT_APPS: [AppType; 8] = [
    AppType::Dsh,
    AppType::WorkBuddy,
    AppType::Claude,
    AppType::Codex,
    AppType::Gemini,
    AppType::GrokBuild,
    AppType::OpenCode,
    AppType::Hermes,
];

/// MCP 相关业务逻辑（v3.7.0 统一结构）
pub struct McpService;

impl McpService {
    /// 只读扫描导入会读的那些用户级配置，列出库里还没有的名字。不写数据库，不改任何应用的文件；
    /// 一个应用读失败只记进 `failed_apps`，不影响其他应用。
    pub fn scan_unmanaged(state: &AppState) -> Result<McpDiscoveryResult, AppError> {
        let managed = state.db.get_all_mcp_servers()?;
        let mut found: IndexMap<String, Vec<String>> = IndexMap::new();
        let mut failed_apps = Vec::new();
        for app in MCP_IMPORT_APPS {
            if matches!(app, AppType::Dsh | AppType::WorkBuddy) {
                let ids = if app == AppType::Dsh {
                    mcp::dsh::discover_ids()
                } else {
                    mcp::workbuddy::discover_ids()
                };
                match ids {
                    Ok(ids) => {
                        for id in ids {
                            if !managed.contains_key(&id) {
                                found.entry(id).or_default().push(app.as_str().into());
                            }
                        }
                    }
                    Err(error) => {
                        log::warn!("Cannot discover {} MCP servers: {error}", app.as_str());
                        failed_apps.push(app.as_str().into());
                    }
                }
                continue;
            }
            match Self::read_from_app(&app) {
                Ok(servers) => {
                    for id in servers.into_keys() {
                        if !managed.contains_key(&id) {
                            found.entry(id).or_default().push(app.as_str().to_string());
                        }
                    }
                }
                Err(err) => {
                    log::warn!("扫描 {} 的 MCP 配置失败: {err}", app.as_str());
                    failed_apps.push(app.as_str().to_string());
                }
            }
        }
        found.sort_keys();
        Ok(McpDiscoveryResult {
            servers: found
                .into_iter()
                .map(|(id, apps)| UnmanagedMcpServer { id, apps })
                .collect(),
            failed_apps,
        })
    }

    // 扫描与导入使用同一份临时配置，不写回应用。
    fn read_from_app(app: &AppType) -> Result<HashMap<String, McpServer>, AppError> {
        let read_live: fn(&mut MultiAppConfig) -> Result<usize, AppError> = match app {
            AppType::Claude => mcp::import_from_claude,
            AppType::Codex => mcp::import_from_codex,
            AppType::Gemini => mcp::import_from_gemini,
            AppType::GrokBuild => mcp::import_from_grokbuild,
            AppType::OpenCode => mcp::import_from_opencode,
            AppType::Hermes => mcp::import_from_hermes,
            _ => return Ok(HashMap::new()),
        };
        // 这几个读取器只填内存里的临时结构，不碰原生文件和数据库
        let mut config = MultiAppConfig::default();
        read_live(&mut config)?;
        Ok(config.mcp.servers.unwrap_or_default())
    }

    /// 获取所有 MCP 服务器（统一结构）
    pub fn get_all_servers(state: &AppState) -> Result<IndexMap<String, McpServer>, AppError> {
        state.db.get_all_mcp_servers()
    }

    /// 添加或更新 MCP 服务器
    pub fn upsert_server(state: &AppState, server: McpServer) -> Result<(), AppError> {
        // 读取旧状态：用于处理“编辑时取消勾选某个应用”的场景（需要从对应 live 配置中移除）
        let prev_apps = state
            .db
            .get_all_mcp_servers()?
            .get(&server.id)
            .map(|s| s.apps.clone())
            .unwrap_or_default();

        state.db.save_mcp_server(&server)?;

        // 处理禁用：若旧版本启用但新版本取消，则需要从该应用的 live 配置移除
        if prev_apps.claude && !server.apps.claude {
            Self::remove_server_from_app(state, &server.id, &AppType::Claude)?;
        }
        if prev_apps.codex && !server.apps.codex {
            Self::remove_server_from_app(state, &server.id, &AppType::Codex)?;
        }
        if prev_apps.gemini && !server.apps.gemini {
            Self::remove_server_from_app(state, &server.id, &AppType::Gemini)?;
        }
        if prev_apps.grokbuild && !server.apps.grokbuild {
            Self::remove_server_from_app(state, &server.id, &AppType::GrokBuild)?;
        }
        if prev_apps.opencode && !server.apps.opencode {
            Self::remove_server_from_app(state, &server.id, &AppType::OpenCode)?;
        }
        if prev_apps.hermes && !server.apps.hermes {
            Self::remove_server_from_app(state, &server.id, &AppType::Hermes)?;
        }

        // 同步到各个启用的应用
        Self::sync_server_to_apps(state, &server)?;

        Ok(())
    }

    /// 删除 MCP 服务器
    pub fn delete_server(state: &AppState, id: &str) -> Result<bool, AppError> {
        let server = state.db.get_all_mcp_servers()?.shift_remove(id);

        if let Some(server) = server {
            state.db.delete_mcp_server(id)?;

            // 从所有应用的 live 配置中移除
            Self::remove_server_from_all_apps(state, id, &server)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// 切换指定应用的启用状态
    pub fn toggle_app(
        state: &AppState,
        server_id: &str,
        app: AppType,
        enabled: bool,
    ) -> Result<(), AppError> {
        if let Some(server) = state
            .db
            .update_mcp_server_app_enabled(server_id, &app, enabled)?
        {
            // 同步到对应应用
            if enabled {
                Self::sync_server_to_app(state, &server, &app)?;
            } else {
                Self::remove_server_from_app(state, server_id, &app)?;
            }
        }

        Ok(())
    }

    /// 将 MCP 服务器同步到所有启用的应用
    fn sync_server_to_apps(_state: &AppState, server: &McpServer) -> Result<(), AppError> {
        for app in server.apps.enabled_apps() {
            Self::sync_server_to_app_no_config(server, &app)?;
        }

        Ok(())
    }

    /// 将 MCP 服务器同步到指定应用
    fn sync_server_to_app(
        _state: &AppState,
        server: &McpServer,
        app: &AppType,
    ) -> Result<(), AppError> {
        Self::sync_server_to_app_no_config(server, app)
    }

    fn sync_server_to_app_no_config(server: &McpServer, app: &AppType) -> Result<(), AppError> {
        match app {
            AppType::Claude => {
                mcp::sync_single_server_to_claude(&Default::default(), &server.id, &server.server)?;
            }
            AppType::ClaudeDesktop => {
                log::debug!("Claude Desktop 3P profiles do not use CC Switch MCP sync, skipping");
            }
            AppType::Codex => {
                // Codex uses TOML format, must use the correct function
                mcp::sync_single_server_to_codex(&Default::default(), &server.id, &server.server)?;
            }
            AppType::Gemini => {
                mcp::sync_single_server_to_gemini(&Default::default(), &server.id, &server.server)?;
            }
            AppType::GrokBuild => {
                mcp::sync_single_server_to_grokbuild(
                    &Default::default(),
                    &server.id,
                    &server.server,
                )?;
            }
            AppType::OpenCode => {
                mcp::sync_single_server_to_opencode(
                    &Default::default(),
                    &server.id,
                    &server.server,
                )?;
            }
            AppType::OpenClaw => {
                // OpenClaw MCP support is still in development (Issue #4834)
                // Skip for now
                log::debug!("OpenClaw MCP support is still in development, skipping sync");
            }
            AppType::Hermes => {
                mcp::sync_single_server_to_hermes(&Default::default(), &server.id, &server.server)?;
            }
            AppType::Dsh => mcp::dsh::sync(&server.id, Some(&server.server))?,
            AppType::WorkBuddy => mcp::workbuddy::sync(&server.id, Some(&server.server))?,
            AppType::Pi => {}
        }
        Ok(())
    }

    /// 从所有曾启用过该服务器的应用中移除
    fn remove_server_from_all_apps(
        state: &AppState,
        id: &str,
        server: &McpServer,
    ) -> Result<(), AppError> {
        // 从所有曾启用的应用中移除
        for app in server.apps.enabled_apps() {
            Self::remove_server_from_app(state, id, &app)?;
        }
        Ok(())
    }

    fn remove_server_from_app(_state: &AppState, id: &str, app: &AppType) -> Result<(), AppError> {
        match app {
            AppType::Claude => mcp::remove_server_from_claude(id)?,
            AppType::ClaudeDesktop => {
                log::debug!("Claude Desktop 3P profiles do not use CC Switch MCP sync, skipping");
            }
            AppType::Codex => mcp::remove_server_from_codex(id)?,
            AppType::Gemini => mcp::remove_server_from_gemini(id)?,
            AppType::GrokBuild => mcp::remove_server_from_grokbuild(id)?,
            AppType::OpenCode => {
                mcp::remove_server_from_opencode(id)?;
            }
            AppType::OpenClaw => {
                // OpenClaw MCP support is still in development
                log::debug!("OpenClaw MCP support is still in development, skipping remove");
            }
            AppType::Hermes => {
                mcp::remove_server_from_hermes(id)?;
            }
            AppType::Dsh => mcp::dsh::sync(id, None)?,
            AppType::WorkBuddy => mcp::workbuddy::sync(id, None)?,
            AppType::Pi => {}
        }
        Ok(())
    }

    /// 手动同步所有启用的 MCP 服务器到对应的应用。
    ///
    /// Best-effort：单个应用投影失败（如 ~/.claude.json 坏 JSON）不阻断
    /// 其余应用——各应用的 live 文件互相独立，一处损坏没有理由让其他
    /// 应用的 MCP 状态陈旧。全部跑完后若有失败，聚合成一个错误上报，
    /// 保留调用方的可见性。
    pub fn sync_all_enabled(state: &AppState) -> Result<(), AppError> {
        let servers = Self::get_all_servers(state)?;

        let mut failures: Vec<String> = Vec::new();
        for app in AppType::all() {
            if let Err(err) = Self::project_servers_to_app(state, &servers, &app) {
                log::warn!("同步 MCP 到 {app:?} 失败: {err}");
                failures.push(format!("{}: {err}", app.as_str()));
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(AppError::Message(format!(
                "部分应用 MCP 同步失败: {}",
                failures.join("; ")
            )))
        }
    }

    /// 只把启用状态投影到单个应用。某个应用的 live 被整体重写后用它做
    /// 定向重投影，避免把无关应用的失败面（如 ~/.claude.json 坏 JSON）
    /// 牵连进目标应用的关键路径。
    pub fn sync_enabled_for_app(state: &AppState, app: &AppType) -> Result<(), AppError> {
        let servers = Self::get_all_servers(state)?;
        Self::project_servers_to_app(state, &servers, app)
    }

    fn project_servers_to_app(
        state: &AppState,
        servers: &IndexMap<String, McpServer>,
        app: &AppType,
    ) -> Result<(), AppError> {
        if matches!(
            app,
            AppType::OpenClaw | AppType::ClaudeDesktop | AppType::Pi
        ) {
            return Ok(());
        }

        for server in servers.values() {
            if server.apps.is_enabled_for(app) {
                Self::sync_server_to_app(state, server, app)?;
            } else {
                Self::remove_server_from_app(state, &server.id, app)?;
            }
        }

        Ok(())
    }

    // ========================================================================
    // 兼容层：支持旧的 v3.6.x 命令（已废弃，将在 v4.0 移除）
    // ========================================================================

    /// [已废弃] 获取指定应用的 MCP 服务器（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use get_all_servers instead")]
    pub fn get_servers(
        state: &AppState,
        app: AppType,
    ) -> Result<HashMap<String, serde_json::Value>, AppError> {
        let all_servers = Self::get_all_servers(state)?;
        let mut result = HashMap::new();

        for (id, server) in all_servers {
            if server.apps.is_enabled_for(&app) {
                result.insert(id, server.server);
            }
        }

        Ok(result)
    }

    /// [已废弃] 设置 MCP 服务器在指定应用的启用状态（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use toggle_app instead")]
    pub fn set_enabled(
        state: &AppState,
        app: AppType,
        id: &str,
        enabled: bool,
    ) -> Result<bool, AppError> {
        Self::toggle_app(state, id, app, enabled)?;
        Ok(true)
    }

    /// [已废弃] 同步启用的 MCP 到指定应用（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use sync_all_enabled instead")]
    pub fn sync_enabled(state: &AppState, app: AppType) -> Result<(), AppError> {
        let servers = Self::get_all_servers(state)?;

        for server in servers.values() {
            if server.apps.is_enabled_for(&app) {
                Self::sync_server_to_app(state, server, &app)?;
            }
        }

        Ok(())
    }

    fn import_from_app(
        state: &AppState,
        app: &AppType,
        selection: Option<&HashSet<String>>,
    ) -> Result<usize, AppError> {
        if *app == AppType::Dsh {
            return mcp::dsh::import(state, selection);
        }
        if *app == AppType::WorkBuddy {
            return mcp::workbuddy::import(state, selection);
        }
        let servers = Self::read_from_app(app)?;
        let existing = state.db.get_all_mcp_servers()?;
        let mut added = 0;
        for (id, server) in servers {
            if selection.is_some_and(|ids| !ids.contains(&id)) {
                continue;
            }
            if let Some(current) = existing.get(&id) {
                let mut merged = current.clone();
                merged.apps.set_enabled_for(app, true);
                state.db.save_mcp_server(&merged)?;
            } else {
                state.db.save_mcp_server(&server)?;
                added += 1;
            }
        }
        Ok(added)
    }

    pub fn import_from_claude(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::Claude, None)
    }

    pub fn import_from_codex(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::Codex, None)
    }

    pub fn import_from_gemini(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::Gemini, None)
    }

    pub fn import_from_grokbuild(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::GrokBuild, None)
    }

    pub fn import_from_opencode(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::OpenCode, None)
    }

    pub fn import_from_hermes(state: &AppState) -> Result<usize, AppError> {
        Self::import_from_app(state, &AppType::Hermes, None)
    }

    /// 从所有支持 MCP 的应用导入服务器，返回新导入的数量。
    ///
    /// Best-effort：单个应用导入失败（如坏 config.toml）不阻断其余应用；
    /// 全部跑完后若有失败，聚合成一个错误上报——历史实现逐应用
    /// `unwrap_or(0)` 吞错，坏文件只会表现为"导入成功 0 个"，用户
    /// 无从得知哪个应用出了问题。
    pub fn import_from_all_apps(state: &AppState) -> Result<usize, AppError> {
        Self::import_selected(state, None)
    }

    /// 同 [`Self::import_from_all_apps`]，`selection` 为 `Some` 时只导入其中列出的名字
    /// （MCP 页上勾选导入）。没勾的条目一律不动，已有同名的也不会顺带勾上这个应用。
    pub fn import_selected(
        state: &AppState,
        selection: Option<&HashSet<String>>,
    ) -> Result<usize, AppError> {
        let mut total = 0;
        let mut failures: Vec<String> = Vec::new();

        for app in MCP_IMPORT_APPS {
            let result = Self::import_from_app(state, &app, selection);
            let app = app.as_str();
            match result {
                Ok(count) => total += count,
                Err(err) => {
                    log::warn!("从 {app} 导入 MCP 失败: {err}");
                    failures.push(format!("{app}: {err}"));
                }
            }
        }

        if failures.is_empty() {
            Ok(total)
        } else {
            Err(AppError::Message(format!(
                "已导入 {total} 个，部分应用导入失败: {}",
                failures.join("; ")
            )))
        }
    }
}
