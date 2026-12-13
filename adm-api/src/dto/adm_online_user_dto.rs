//! # 在线用户 DTO
//!
//! 在线用户只有两类请求：分页查询（带关键字 / 客户端 / 用户筛选）与上限设置。
//! 都不是「一张表一套 CRUD」，所以手写而不走 `#[crud_dto]`。

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 在线用户分页查询
///
/// 筛选在内存里做：在线集合本身只有「会话 ID + 到期时刻」，账号名、IP、客户端
/// 都要回表补，一次扫描的结果本来就在手上，再拼一条 SQL 条件只是多一次往返。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineUserQueryDto {
    /// 关键字：账号 / 昵称 / 登录 IP / 会话 ID
    pub keyword: Option<String>,
    /// 客户端类型：web/ios/android/pc/other
    pub client_type: Option<String>,
    /// 只看某个用户的会话
    pub user_id: Option<u64>,
    /// 页码，从 1 开始
    pub page: Option<u64>,
    /// 每页条数，默认 20，最大 200
    pub size: Option<u64>,
}

/// # 在线数上限设置
///
/// 两个值都是「同时在线会话条数」，`0` 表示不限制。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmOnlineLimitDto {
    /// 全局同时在线会话上限
    pub max_online_total: u64,
    /// 单账号同时在线会话上限
    pub max_online_per_user: u64,
}

/// # 账号级同时在线数上限
///
/// `maxOnlinePerUser` 传 `null`（或整个字段省略）表示**删除该账号的专属配置**，
/// 回到全局默认；传数字（含 `0`，表示该账号不限制）则写入/覆盖。
///
/// 用 `Option` 而不是约定一个魔法值（如 -1）：数字里没有一个值能安全地表示
/// 「删掉这条配置」——`0` 已经是「不限制」的合法业务值。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserOnlineLimitDto {
    /// 该账号的同时在线会话上限；`null` = 删除专属配置、回到全局默认
    pub max_online_per_user: Option<u64>,
}
