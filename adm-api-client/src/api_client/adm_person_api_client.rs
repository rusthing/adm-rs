use crate::dto::*;
use crate::vo::*;
use robotech::macros::feign;
use robotech::micro_svc::FeignApiClient;

/// # 人员档案 API 客户端
///
/// 路由前缀 `/adm/person`，与 `AdmPersonCtrl` 一一对应。dtw 的定位卡绑定页
/// 直接新增人员时用 `get_by_query_dto` 按身份证号 / 手机号判重，再用 `add`
/// 建档。⚠️ 批量接口（`list_by_query_dto` 等）受 `list_vo` 影响返回脱敏号码，
/// 只有单条详情接口 `AdmPersonVo` 给原值，判重必须走它。
#[feign]
pub struct AdmPersonApiClient {
    client: FeignApiClient,
}

impl AdmPersonApiClient {
    pub fn new(client: FeignApiClient) -> Self {
        Self { client }
    }
}
