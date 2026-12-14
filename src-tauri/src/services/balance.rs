//! 供应商余额查询服务
//!
//! 支持 DeepSeek、StepFun、SiliconFlow、OpenRouter、Novita AI、NewAPI、88API 的账户余额查询。
//! 返回 UsageResult 格式，与现有用量系统无缝对接。
//!
//! 错误通道语义（与 coding_plan / subscription 两个服务保持一致）：
//! - `Err(String)` = 瞬时传输失败（网络不可达/超时/读体中断）。前端 invoke reject，
//!   react-query 触发 retry 并保留上一次成功的 data（天然 keep-last-good）。
//! - `Ok(success:false)` = 确定性失败（空 key/未知供应商/鉴权/非 2xx/响应体非法 JSON），
//!   立即透出错误文案。判定按 reqwest 错误种类在折叠点完成，不依赖错误文案匹配。

use crate::provider::{UsageData, UsageResult};
use std::time::Duration;
use url::Url;

// ── 供应商检测 ──────────────────────────────────────────────

enum BalanceProvider {
    DeepSeek,
    StepFun,
    SiliconFlow,
    SiliconFlowEn,
    OpenRouter,
    NovitaAI,
    NewAPI,
    /// 88API（New API 部署）。保存请求地址的 origin：88api.ai 和大陆直连域名
    /// 88api.net（及其子域名）都提供同一个余额接口，Codex 等应用的地址还带 `/v1`；
    /// 查询沿用用户填的域名，用 .net 的大陆用户就查 .net。
    Api88(String),
}

/// 只认 HTTPS 下的 88api.ai、88api.net 及其子域名（按 host 标签边界匹配），不认
/// 88api.ai.example.com 这类伪造后缀或出现在路径里的域名，避免把 Key 发给别的站。
fn api88_origin(base_url: &str) -> Option<String> {
    let url = url::Url::parse(base_url.trim()).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if !["88api.ai", "88api.net"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
    {
        return None;
    }
    Some(match url.port() {
        Some(port) => format!("https://{host}:{port}"),
        None => format!("https://{host}"),
    })
}

fn detect_provider(base_url: &str) -> Option<BalanceProvider> {
    if let Some(origin) = api88_origin(base_url) {
        return Some(BalanceProvider::Api88(origin));
    }
    let url = base_url.to_lowercase();
    if url.contains("api.deepseek.com") {
        Some(BalanceProvider::DeepSeek)
    } else if url.contains("api.stepfun.ai") || url.contains("api.stepfun.com") {
        Some(BalanceProvider::StepFun)
    } else if url.contains("api.siliconflow.cn") {
        Some(BalanceProvider::SiliconFlow)
    } else if url.contains("api.siliconflow.com") {
        Some(BalanceProvider::SiliconFlowEn)
    } else if url.contains("openrouter.ai") {
        Some(BalanceProvider::OpenRouter)
    } else if url.contains("api.novita.ai") {
        Some(BalanceProvider::NovitaAI)
    } else if url.contains("newapi") || url.contains("new-api") {
        Some(BalanceProvider::NewAPI)
    } else {
        None
    }
}

fn make_error(msg: String) -> UsageResult {
    UsageResult {
        success: false,
        data: None,
        error: Some(msg),
    }
}

fn make_auth_error(status: reqwest::StatusCode) -> UsageResult {
    UsageResult {
        success: false,
        data: Some(vec![UsageData {
            plan_name: None,
            remaining: None,
            total: None,
            used: None,
            unit: None,
            is_valid: Some(false),
            invalid_message: Some(format!("Authentication failed (HTTP {status})")),
            extra: None,
        }]),
        error: Some(format!("Authentication failed (HTTP {status})")),
    }
}

// ── DeepSeek ────────────────────────────────────────────────
// GET https://api.deepseek.com/user/balance
// Response: { balance_infos: [{ currency, total_balance, granted_balance, topped_up_balance }], is_available }

async fn query_deepseek(api_key: &str) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();

    let resp = client
        .get("https://api.deepseek.com/user/balance")
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(format!("Network error: {e}")),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    // 先 bytes() 再解析：读体失败（超时/连接中断）是瞬时 → Err；拿到完整响应体
    // 后解析失败才是确定性。reqwest 的 json() 把读体错误也包成 decode，无法区分。
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return Err(format!("Failed to read response: {e}")),
    };
    let body: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return Ok(make_error(format!("Failed to parse response: {e}"))),
    };

    let is_available = body
        .get("is_available")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut data = Vec::new();

    if let Some(infos) = body.get("balance_infos").and_then(|v| v.as_array()) {
        for info in infos {
            let currency = info
                .get("currency")
                .and_then(|v| v.as_str())
                .unwrap_or("CNY");
            let total = parse_f64_field(info, "total_balance");

            data.push(UsageData {
                plan_name: Some(currency.to_string()),
                remaining: total,
                total: None,
                used: None,
                unit: Some(currency.to_string()),
                is_valid: Some(is_available),
                invalid_message: if !is_available {
                    Some("Insufficient balance".to_string())
                } else {
                    None
                },
                extra: None,
            });
        }
    }

    Ok(UsageResult {
        success: true,
        data: if data.is_empty() { None } else { Some(data) },
        error: None,
    })
}

// ── StepFun ─────────────────────────────────────────────────
// GET https://api.stepfun.com/v1/accounts
// Response: { object, type, balance, total_cash_balance, total_voucher_balance }

async fn query_stepfun(api_key: &str) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();

    let resp = client
        .get("https://api.stepfun.com/v1/accounts")
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(format!("Network error: {e}")),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    // 先 bytes() 再解析：读体失败（超时/连接中断）是瞬时 → Err；拿到完整响应体
    // 后解析失败才是确定性。reqwest 的 json() 把读体错误也包成 decode，无法区分。
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return Err(format!("Failed to read response: {e}")),
    };
    let body: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return Ok(make_error(format!("Failed to parse response: {e}"))),
    };

    let balance = parse_f64_field(&body, "balance").unwrap_or(0.0);

    Ok(UsageResult {
        success: true,
        data: Some(vec![UsageData {
            plan_name: Some("StepFun".to_string()),
            remaining: Some(balance),
            total: None,
            used: None,
            unit: Some("CNY".to_string()),
            is_valid: Some(true),
            invalid_message: None,
            extra: None,
        }]),
        error: None,
    })
}

// ── SiliconFlow ─────────────────────────────────────────────
// GET https://api.siliconflow.cn/v1/user/info (or .com for EN)
// Response: { code, data: { balance, chargeBalance, totalBalance, status } }

async fn query_siliconflow(api_key: &str, is_cn: bool) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();

    let domain = if is_cn {
        "api.siliconflow.cn"
    } else {
        "api.siliconflow.com"
    };
    let url = format!("https://{domain}/v1/user/info");

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(format!("Network error: {e}")),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    // 先 bytes() 再解析：读体失败（超时/连接中断）是瞬时 → Err；拿到完整响应体
    // 后解析失败才是确定性。reqwest 的 json() 把读体错误也包成 decode，无法区分。
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return Err(format!("Failed to read response: {e}")),
    };
    let body: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return Ok(make_error(format!("Failed to parse response: {e}"))),
    };

    let data = match body.get("data") {
        Some(d) => d,
        None => return Ok(make_error("Missing 'data' field in response".to_string())),
    };

    let total_balance = parse_f64_field(data, "totalBalance").unwrap_or(0.0);

    let unit = if is_cn { "CNY" } else { "USD" };
    let plan_name = if is_cn {
        "SiliconFlow"
    } else {
        "SiliconFlow (EN)"
    };

    Ok(UsageResult {
        success: true,
        data: Some(vec![UsageData {
            plan_name: Some(plan_name.to_string()),
            remaining: Some(total_balance),
            total: None,
            used: None,
            unit: Some(unit.to_string()),
            is_valid: Some(true),
            invalid_message: None,
            extra: None,
        }]),
        error: None,
    })
}

// ── OpenRouter ──────────────────────────────────────────────
// GET https://openrouter.ai/api/v1/credits
// Response: { data: { total_credits, total_usage } }

async fn query_openrouter(api_key: &str) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();

    let resp = client
        .get("https://openrouter.ai/api/v1/credits")
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(format!("Network error: {e}")),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    // 先 bytes() 再解析：读体失败（超时/连接中断）是瞬时 → Err；拿到完整响应体
    // 后解析失败才是确定性。reqwest 的 json() 把读体错误也包成 decode，无法区分。
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return Err(format!("Failed to read response: {e}")),
    };
    let body: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return Ok(make_error(format!("Failed to parse response: {e}"))),
    };

    let data = body.get("data").unwrap_or(&body);
    let total_credits = parse_f64_field(data, "total_credits").unwrap_or(0.0);
    let total_usage = parse_f64_field(data, "total_usage").unwrap_or(0.0);
    let remaining = total_credits - total_usage;

    Ok(UsageResult {
        success: true,
        data: Some(vec![UsageData {
            plan_name: Some("OpenRouter".to_string()),
            remaining: Some(remaining),
            total: Some(total_credits),
            used: Some(total_usage),
            unit: Some("USD".to_string()),
            is_valid: Some(remaining > 0.0),
            invalid_message: if remaining <= 0.0 {
                Some("No credits remaining".to_string())
            } else {
                None
            },
            extra: None,
        }]),
        error: None,
    })
}

// ── Novita AI ───────────────────────────────────────────────
// GET https://api.novita.ai/v3/user/balance
// Response: { availableBalance, cashBalance, creditLimit, outstandingInvoices }
// 金额单位：0.0001 USD

async fn query_novita(api_key: &str) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();

    let resp = client
        .get("https://api.novita.ai/v3/user/balance")
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(format!("Network error: {e}")),
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    // 先 bytes() 再解析：读体失败（超时/连接中断）是瞬时 → Err；拿到完整响应体
    // 后解析失败才是确定性。reqwest 的 json() 把读体错误也包成 decode，无法区分。
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return Err(format!("Failed to read response: {e}")),
    };
    let body: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return Ok(make_error(format!("Failed to parse response: {e}"))),
    };

    // Novita 金额单位为 0.0001 USD，需除以 10000 转为 USD
    let available = parse_f64_field(&body, "availableBalance").unwrap_or(0.0) / 10000.0;

    Ok(UsageResult {
        success: true,
        data: Some(vec![UsageData {
            plan_name: Some("Novita AI".to_string()),
            remaining: Some(available),
            total: None,
            used: None,
            unit: Some("USD".to_string()),
            is_valid: Some(available > 0.0),
            invalid_message: if available <= 0.0 {
                Some("No balance remaining".to_string())
            } else {
                None
            },
            extra: None,
        }]),
        error: None,
    })
}

// ── NewAPI ─────────────────────────────────────────────────
// GET {newapi-origin}/api/usage/token
// Response:
// { code, message, data: { object, name, total_granted, total_used, total_available, unlimited_quota } }
//
// NewAPI 通常把模型 API 暴露在 /v1，但 token usage 查询在站点根路径的
// /api/usage/token；因此需要从用户填写的 base_url 中保留 origin，替换 path。

const NEWAPI_QUOTA_PER_USD: f64 = 500_000.0;

fn newapi_usage_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        return Err("Base URL is empty".to_string());
    }

    let mut url = Url::parse(trimmed).map_err(|e| format!("Invalid base URL: {e}"))?;
    url.set_path("/api/usage/token");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string())
}

fn quota_to_usd(value: Option<f64>) -> Option<f64> {
    value.map(|v| v / NEWAPI_QUOTA_PER_USD)
}

fn newapi_response_is_success(body: &serde_json::Value) -> bool {
    body.get("success")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
        || matches!(
            body.get("code").and_then(|value| value.as_i64()),
            Some(0 | 200)
        )
        || body
            .get("code")
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
}
async fn query_token_usage(
    url: String,
    api_key: &str,
    parse: fn(&serde_json::Value) -> UsageResult,
) -> Result<UsageResult, String> {
    let client = crate::proxy::http_client::get();
    let resp = client
        .get(url)
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(make_auth_error(status));
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(make_error("Unknown balance provider".to_string()));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(make_error(format!("API error (HTTP {status}): {body}")));
    }

    match resp.json().await {
        Ok(body) => Ok(parse(&body)),
        Err(e) => Ok(make_error(format!("Failed to parse response: {e}"))),
    }
}

async fn query_newapi(base_url: &str, api_key: &str) -> Result<UsageResult, String> {
    let url = match newapi_usage_url(base_url) {
        Ok(url) => url,
        Err(e) => return Ok(make_error(e)),
    };
    query_token_usage(url, api_key, parse_newapi_balance).await
}

fn parse_newapi_balance(body: &serde_json::Value) -> UsageResult {
    let ok = newapi_response_is_success(body);
    let message = body
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("Query failed");
    if !ok {
        return UsageResult {
            success: false,
            data: Some(vec![UsageData {
                plan_name: Some("NewAPI".to_string()),
                remaining: None,
                total: None,
                used: None,
                unit: None,
                is_valid: Some(false),
                invalid_message: Some(message.to_string()),
                extra: None,
            }]),
            error: Some(message.to_string()),
        };
    }

    let data = match body.get("data") {
        Some(d) => d,
        None => return make_error("Missing 'data' field in response".to_string()),
    };

    let unlimited = data
        .get("unlimited_quota")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let name = data
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("NewAPI Token");

    UsageResult {
        success: true,
        data: Some(vec![UsageData {
            plan_name: Some(name.to_string()),
            remaining: if unlimited {
                None
            } else {
                quota_to_usd(parse_f64_field(data, "total_available"))
            },
            total: quota_to_usd(parse_f64_field(data, "total_granted")),
            used: quota_to_usd(parse_f64_field(data, "total_used")),
            unit: Some("USD".to_string()),
            is_valid: Some(true),
            invalid_message: None,
            extra: if unlimited {
                Some("Unlimited quota".to_string())
            } else {
                None
            },
        }]),
        error: None,
    }
}

// ── 88API ───────────────────────────────────────────────────
// GET {origin}/api/usage/token/，用推理用的 API Key（Bearer）认证。
// Response: { code: true, message, data: { unlimited_quota, total_available, total_used,
//   total_granted, user_quota?: { total_available, total_used } } }
// - user_quota 是 Key 所属账户的钱包，只有在 88API 控制台给这个 Key 打开
//   「允许查询用户额度」后才返回（88API 的「填入 CC Switch」默认会打开）
// - 其余字段是 Key 自己的额度，只有设了上限（unlimited_quota=false）才有意义
// 额度单位：500000 = ¥1，站点按人民币结算。

const API88_QUOTA_PER_CNY: f64 = 500000.0;

async fn query_88api(origin: &str, api_key: &str) -> Result<UsageResult, String> {
    query_token_usage(
        format!("{origin}/api/usage/token/"),
        api_key,
        parse_88api_balance,
    )
    .await
}

fn parse_88api_balance(body: &serde_json::Value) -> UsageResult {
    let ok = body.get("code").and_then(|v| v.as_bool()) == Some(true);
    let Some(data) = body.get("data").filter(|d| ok && d.is_object()) else {
        let message = body
            .get("message")
            .and_then(|v| v.as_str())
            .filter(|m| !m.is_empty())
            .unwrap_or("Invalid 88API balance response");
        return make_error(message.to_string());
    };
    let amount = |obj: &serde_json::Value, field: &str| {
        parse_f64_field(obj, field)
            .map(|v| v / API88_QUOTA_PER_CNY)
            .filter(|v| v.is_finite())
    };

    let mut rows = Vec::new();
    if let Some(wallet) = data.get("user_quota").filter(|v| v.is_object()) {
        let Some(remaining) = amount(wallet, "total_available") else {
            return make_error("Missing or invalid 88API wallet balance".to_string());
        };
        rows.push(UsageData {
            plan_name: Some("88API".to_string()),
            remaining: Some(remaining),
            total: None,
            used: None,
            unit: Some("CNY".to_string()),
            // 余额用完不代表 Key 失效（同 OpenRouter，#8175）
            is_valid: Some(true),
            invalid_message: None,
            extra: None,
        });
    }
    if data.get("unlimited_quota").and_then(|v| v.as_bool()) == Some(false) {
        rows.push(UsageData {
            plan_name: Some("88API Key".to_string()),
            remaining: amount(data, "total_available"),
            total: amount(data, "total_granted"),
            used: amount(data, "total_used"),
            unit: Some("CNY".to_string()),
            is_valid: Some(true),
            invalid_message: None,
            extra: None,
        });
    }
    if rows.is_empty() {
        // 不限额的 Key 又没开「允许查询用户额度」：没有可显示的数字，说明原因
        return make_error(
            "Turn on \"Allow querying user quota\" for this key in the 88API console to show the wallet balance"
                .to_string(),
        );
    }
    UsageResult {
        success: true,
        data: Some(rows),
        error: None,
    }
}

// ── 工具函数 ────────────────────────────────────────────────

/// 解析 JSON 字段为 f64，兼容数字和字符串格式
fn parse_f64_field(obj: &serde_json::Value, field: &str) -> Option<f64> {
    obj.get(field).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    })
}

// ── 公开入口 ────────────────────────────────────────────────

/// 查询余额。瞬时传输失败返回 `Err`（前端 reject → retry + 保留上次成功值），
/// 确定性失败返回 `Ok(success:false)`（见模块级文档）。
pub async fn get_balance(base_url: &str, api_key: &str) -> Result<UsageResult, String> {
    if api_key.trim().is_empty() {
        return Ok(UsageResult {
            success: false,
            data: None,
            error: Some("API key is empty".to_string()),
        });
    }

    match detect_provider(base_url) {
        Some(BalanceProvider::DeepSeek) => query_deepseek(api_key).await,
        Some(BalanceProvider::StepFun) => query_stepfun(api_key).await,
        Some(BalanceProvider::SiliconFlow) => query_siliconflow(api_key, true).await,
        Some(BalanceProvider::SiliconFlowEn) => query_siliconflow(api_key, false).await,
        Some(BalanceProvider::OpenRouter) => query_openrouter(api_key).await,
        Some(BalanceProvider::NovitaAI) => query_novita(api_key).await,
        Some(BalanceProvider::Api88(origin)) => query_88api(&origin, api_key).await,
        Some(BalanceProvider::NewAPI) => query_newapi(base_url, api_key).await,
        None => Ok(make_error("Unknown balance provider".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn api88_detection_uses_the_https_origin_of_88api_hosts_only() {
        for (base_url, origin) in [
            ("https://api.88api.ai", "https://api.88api.ai"),
            ("https://api.88api.ai/v1", "https://api.88api.ai"),
            ("https://88api.ai/v1/", "https://88api.ai"),
            ("HTTPS://API.88API.AI", "https://api.88api.ai"),
            ("https://api.88api.net", "https://api.88api.net"),
            ("https://api.88api.net/v1", "https://api.88api.net"),
            ("https://88api.net./v1", "https://88api.net"),
            ("https://api.88api.net:443/v1", "https://api.88api.net"),
        ] {
            assert_eq!(
                api88_origin(base_url).as_deref(),
                Some(origin),
                "{base_url}"
            );
        }
        for base_url in [
            "http://api.88api.ai",
            "https://88api.ai.example.com",
            "https://example.com/88api.ai",
            "https://not88api.ai",
            "http://api.88api.net/v1",
            "https://88api.net.example.com/v1",
            "https://example.com/88api.net/v1",
            "api.88api.net/v1",
            "",
        ] {
            assert!(api88_origin(base_url).is_none(), "{base_url}");
        }
        assert!(matches!(
            detect_provider("https://api.88api.ai/v1"),
            Some(BalanceProvider::Api88(_))
        ));
        assert!(matches!(
            detect_provider("https://api.88api.net/v1"),
            Some(BalanceProvider::Api88(origin)) if origin == "https://api.88api.net"
        ));
    }

    /// 2026-10-23 线上实测原文（Key 开了「允许查询用户额度」，不限额）。
    const API88_WALLET_BODY: &str = r#"{"code":true,"data":{"expires_at":0,"model_limits":{},"model_limits_enabled":false,"name":"test","object":"token_usage","total_available":-14386383,"total_granted":0,"total_used":14386383,"unlimited_quota":true,"user_quota":{"total_available":392024117933,"total_used":2702615323}},"message":"ok"}"#;

    #[test]
    fn api88_unlimited_key_shows_the_account_wallet_in_cny() {
        let body: serde_json::Value = serde_json::from_str(API88_WALLET_BODY).unwrap();
        let result = parse_88api_balance(&body);
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].plan_name.as_deref(), Some("88API"));
        assert_eq!(data[0].remaining, Some(784048.235866));
        assert_eq!(data[0].unit.as_deref(), Some("CNY"));
        assert_eq!(data[0].is_valid, Some(true));
    }

    #[test]
    fn api88_limited_key_adds_its_own_quota_after_the_wallet() {
        let result = parse_88api_balance(&json!({
            "code": true,
            "data": {
                "unlimited_quota": false,
                "total_available": 2500000,
                "total_used": "2500000",
                "total_granted": 5000000,
                "user_quota": { "total_available": 500000, "total_used": 0 }
            }
        }));
        let data = result.data.unwrap();
        assert_eq!(data.len(), 2);
        assert_eq!(data[0].remaining, Some(1.0));
        assert_eq!(data[1].plan_name.as_deref(), Some("88API Key"));
        assert_eq!(data[1].remaining, Some(5.0));
        assert_eq!(data[1].used, Some(5.0));
        assert_eq!(data[1].total, Some(10.0));

        // 没开「允许查询用户额度」时只剩 Key 自己的额度
        let result = parse_88api_balance(&json!({
            "code": true,
            "data": { "unlimited_quota": false, "total_available": 500000, "total_used": 0, "total_granted": 500000 }
        }));
        let data = result.data.unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].plan_name.as_deref(), Some("88API Key"));
        assert_eq!(data[0].remaining, Some(1.0));
    }

    #[test]
    fn api88_reports_why_no_balance_can_be_shown() {
        let result = parse_88api_balance(&json!({
            "code": true,
            "data": { "unlimited_quota": true, "total_available": -100 }
        }));
        assert!(!result.success);
        assert!(result.data.is_none());
        assert!(result.error.unwrap().contains("Allow querying user quota"));

        for body in [
            json!({ "success": false, "message": "无效的令牌" }),
            json!({ "code": true, "data": null }),
            json!({ "code": true, "data": { "user_quota": { "total_available": "inf" } } }),
            json!({}),
        ] {
            let result = parse_88api_balance(&body);
            assert!(!result.success, "unexpected success for {body}");
            assert!(result.error.is_some());
        }
        let msg = parse_88api_balance(&json!({ "success": false, "message": "无效的令牌" }))
            .error
            .unwrap();
        assert_eq!(msg, "无效的令牌");
    }

    #[test]
    fn newapi_usage_url_uses_origin_for_v1_base_url() {
        assert_eq!(
            newapi_usage_url("https://newapi.example.com/v1").unwrap(),
            "https://newapi.example.com/api/usage/token"
        );
    }

    #[test]
    fn newapi_usage_url_uses_origin_for_full_endpoint_url() {
        assert_eq!(
            newapi_usage_url("https://newapi.example.com/v1/chat/completions?x=1").unwrap(),
            "https://newapi.example.com/api/usage/token"
        );
    }

    #[test]
    fn quota_to_usd_converts_newapi_quota_units() {
        assert_eq!(quota_to_usd(Some(500_000.0)), Some(1.0));
    }

    #[test]
    fn newapi_response_accepts_boolean_and_numeric_success_codes() {
        assert!(newapi_response_is_success(
            &serde_json::json!({ "success": true })
        ));
        assert!(newapi_response_is_success(
            &serde_json::json!({ "code": true })
        ));
        assert!(newapi_response_is_success(
            &serde_json::json!({ "code": 0 })
        ));
        assert!(!newapi_response_is_success(
            &serde_json::json!({ "code": 1 })
        ));
    }
}
