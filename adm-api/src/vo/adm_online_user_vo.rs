//! # 在线用户 VO
//!
//! 「在线」的判定只有一条：**网关的活跃键还在**。登录日志里 `logout_ms IS NULL`
//! 只是「未结算」，空闲超时的会话要等结算任务补写结束时间，拿它当在线口径会把
//! 已经掉线的人算进来。所以这里的列表与计数都以 Redis 在线集合为准，登录日志
//! 只提供会话资料（IP、设备、登录时间）。
//!
//! 所有 ID 用 `U64` 下发（JSON 字符串），避免 JS 雪花 ID 精度丢失。

use robotech::api::{PageRx, U64};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 一条在线会话
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineUserVo {
    /// 会话 ID（= `adm_login_log.id`，令牌里的 `jti`）
    pub id: U64,
    /// 用户 ID；历史会话可能为空
    pub user_id: Option<U64>,
    /// 登录账号
    pub user_name: Option<String>,
    /// 昵称
    pub nick_name: Option<String>,
    /// 登录 IP
    pub login_ip: String,
    /// 客户端类型：web/ios/android/pc/other
    pub client_type: Option<String>,
    /// 设备标识（雪花 ID）
    pub device_id: Option<U64>,
    /// 登录时间戳（毫秒）
    pub login_ms: U64,
    /// 最后一次通过网关鉴权的请求时间（毫秒）
    pub last_active_ms: U64,
    /// 空闲到期时刻（毫秒）：`last_active_ms + idle_ms`
    pub expire_ms: U64,
    /// 该会话的空闲时长（毫秒）
    pub idle_ms: U64,
    /// 该账号生效的同时在线会话上限；0 = 不限制
    ///
    /// 已按「账号专属值优先、否则全局默认」解析过，页面直接展示即可。
    pub max_online_per_user: U64,
    /// 这个上限是否来自账号专属配置（`adm_user_online_limit`）
    ///
    /// `true` 表示该账号被单独指定过，页面可以标注出来；`false` 表示用全局默认。
    pub per_user_limit_custom: bool,
}

/// # 按客户端类型分组的在线会话数
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineClientCountVo {
    /// 客户端类型；为空表示历史会话没有记录
    pub client_type: Option<String>,
    /// 该类型的在线会话数
    pub count: U64,
}

/// # 在线汇总
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineStatsVo {
    /// 当前在线会话数
    pub online_total: U64,
    /// 当前在线账号数（按用户去重）
    pub online_users: U64,
    /// 按客户端类型分布
    pub client_counts: Vec<AdmOnlineClientCountVo>,
    /// 全局同时在线会话上限；0 = 不限制
    pub max_online_total: U64,
    /// 单账号同时在线会话上限；0 = 不限制
    pub max_online_per_user: U64,
    /// 在线集合是否由网关维护
    ///
    /// `false` 表示网关还是旧版本（不写在线集合）或 Redis 不可用，列表与计数
    /// 退回「登录日志 + 活跃键校验」的兜底口径，精度略差但不会漏人。
    pub gateway_tracking: bool,
}

/// # 在线用户分页响应
///
/// 列表与汇总一次返回：页面每 10 秒刷新一次，分成两个接口等于把同一份扫描
/// 做两遍。
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineUserPageVo {
    /// 分页明细
    pub page: PageRx<AdmOnlineUserVo>,
    /// 汇总（不受关键字/客户端筛选影响）
    pub stats: AdmOnlineStatsVo,
}

/// # 在线数上限
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineLimitVo {
    /// 全局同时在线会话上限；0 = 不限制
    pub max_online_total: U64,
    /// 单账号同时在线会话上限（全局默认）；0 = 不限制
    pub max_online_per_user: U64,
}

/// # 某账号的同时在线数上限
///
/// 账号级配置优先，没有配置才回落到 `adm_option.max_online_per_user`。
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserOnlineLimitVo {
    /// 账号 ID
    pub user_id: U64,
    /// 该账号生效的同时在线会话上限；0 = 不限制
    pub max_online_per_user: U64,
    /// `true` 表示用的是全局默认值（本账号没有专属配置）
    pub inherited: bool,
}
