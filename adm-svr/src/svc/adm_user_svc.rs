//! # 用户（账号）服务
//!
//! 除了框架生成的 CRUD，这里只做一件事：**写库前把三套口令封成最终摘要**。
//!
//! ## 为什么必须在这里做
//!
//! 模型约定库里存的是 `SM3(小写(SM3(明文)) + 小写(密码组合码))`：内层摘要由前端
//! 算（明文不过网），外层摘要与组合码必须由服务端生成。如果原样落库，存进去的
//! 就只是内层摘要，登录时再算一遍外层永远对不上——「写得进、登不进」。
//!
//! 组合码由服务端随机生成而不是接收调用方传的：组合码一旦由客户端指定，它就
//! 失去了「同一口令在不同行产生不同摘要」的作用。
//!
//! ## 覆盖范围
//!
//! `add` / `modify` / `save` 三个写入口都挂上了。`save` 是 upsert，绕过它等于
//! 留一条「用 save 写明文摘要」的后门。
//!
//! ## 读不回来
//!
//! `AdmUserVo` 里没有口令列，所以前端拿不到已存的口令摘要，也就不存在「把
//! 原值再提交一次」被二次摘要的机会；要改口令就重新输一次。
//!
//! ## 与登录的关系
//!
//! 登录（`AdmAuthSvc::login`）用同一个 [`AdmPasswordUtils::verify`] 校验，
//! 两边口径一致，改算法只改那一处。

use crate::dao::{AdmLockLogDao, AdmOptionDao};
use crate::dto::{
    AdmInitPasswordRuleDto, AdmUserAddDto, AdmUserBatchEnabledDto, AdmUserModifyDto,
    AdmUserSaveDto, AdmUserSyncDto,
};
use crate::mo::{adm_lock_log, adm_option, adm_person, adm_user};
use crate::utils::{
    AdmPasswordUtils, AdmTokenUtils, InitPasswordContext, InitPasswordRule,
    OPTION_INIT_PASSWORD_CHARSET, OPTION_INIT_PASSWORD_FIXED, OPTION_INIT_PASSWORD_LENGTH,
    OPTION_INIT_PASSWORD_MODE, OPTION_INIT_PASSWORD_SUFFIX_LEN, OPTION_INIT_PASSWORD_TEMPLATE,
    normalize_id_card, refresh_adm_option_cache,
};
use crate::vo::{AdmInitPasswordRuleVo, AdmInitPasswordVo, AdmUserBatchEnabledVo};
use robotech::dao::{DaoError, data_scope_condition};
use robotech::db::get_db_conn;
use robotech::macros::svc;
use sea_orm::{
    ActiveValue, ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder, Set,
};
use std::borrow::Cow;
use validator::ValidationError;
use wheel_rs::sm3_utils::sm3_hex;
use wheel_rs::time_utils::now_ms;

// `SvcError`、`ConnectionTrait`、`Validate` 等由 `#[svc]` 注入，这里不能再 use
// 一遍（E0252 重复引入）。

/// # 用户（账号）服务
///
/// 三个写方法都先过口令封存钩子，再走框架的 CRUD。
///
/// 批量查询返回 `AdmUserListVo`：手机号、邮箱、身份证、实名四个可定位个人的
/// 字段只出遮蔽结果；单条详情继续用 `AdmUserVo` 回显原值。
#[svc(
    list_vo = AdmUserListVo,
    before_add = seal_passwords_on_add,
    before_modify = seal_passwords_on_modify,
    after_modify = revoke_sessions_on_disable,
    before_save = seal_passwords_on_save,
    before_sync = validate_user_id_card_on_sync
)]
pub struct AdmUserSvc;

/// # 停用账号后立即撤销其全部会话
///
/// 挂在 `after_modify` 上：单条编辑里把 `enabled` 改为 `false` 时，网关仍持有
/// 该账号的活跃会话键，必须像改密一样删掉 `adm:sess:active:*`，否则旧令牌在
/// 过期前还能继续调业务接口。`before_modify` 拿不到修改前的状态，这里以更新后
/// 的 `enabled` 为准；重复停用已停用账号时没有活跃会话，`revoke_all` 是空操作。
#[allow(clippy::result_large_err)]
async fn revoke_sessions_on_disable<C>(
    _modify_dto: AdmUserModifyDto,
    one: crate::vo::AdmUserVo,
    _db: &C,
) -> Result<crate::vo::AdmUserVo, SvcError>
where
    C: ConnectionTrait + Sync,
{
    if !one.enabled {
        let user_id = *one.id;
        if let Err(error) = AdmTokenUtils::revoke_all(user_id).await {
            tracing::warn!("停用账号 {user_id} 后撤销会话失败: {error}");
        }
    }
    Ok(one)
}

/// # 封存一对「口令 + 组合码」
///
/// ## 参数
/// * `pswd` - 调用方传的口令，约定是 `SM3(明文)` 的 64 位十六进制
/// * `salt` - 调用方传的组合码，**会被忽略**（服务端自己生成）
///
/// ## 返回值
/// * `Ok((Some(摘要), Some(组合码)))` - 传了口令：返回最终的库内值
/// * `Ok((None, None))` - 没传口令：两列都不写，保留库里原值
/// * `Err(SvcError)` - 传了但不是一次摘要（多半是直接传了明文）
///
/// ## 为什么「没传」要连同组合码一起置空
///
/// 只换组合码不换口令，会让原本正确的口令当场失效——这是最容易踩的坑，
/// 所以两列要么一起写，要么一起不写。
#[allow(clippy::result_large_err)]
fn seal_pswd_pair(
    pswd: Option<String>,
    _salt: Option<String>,
) -> Result<(Option<String>, Option<String>), SvcError> {
    match pswd {
        None => Ok((None, None)),
        // 空串与空白串按「没设置」处理：审核 / 支付口令允许留空，
        // 前端清空输入框后提交空串不应该被当成非法摘要。
        Some(first_hash) if first_hash.trim().is_empty() => Ok((None, None)),
        Some(first_hash) => {
            let first_hash = first_hash.trim().to_string();
            if !AdmPasswordUtils::is_first_hash(&first_hash) {
                return Err(invalid_first_hash());
            }
            let generated = AdmPasswordUtils::gen_salt();
            let sealed = AdmPasswordUtils::seal(&first_hash, &generated);
            Ok((Some(sealed), Some(generated)))
        }
    }
}

/// # 一次摘要格式不对
///
/// 归到 `SvcError::Validation`：控制器映射成 400，消息直接说明期望的形态，
/// 免得调用方以为是密码策略拒绝。
fn invalid_first_hash() -> SvcError {
    let mut error = ValidationError::new("invalid_password_hash");
    error.message = Some(Cow::Owned(
        "口令必须是 SM3(明文) 的 64 位小写十六进制，不能直接传明文".to_string(),
    ));
    SvcError::Validation(error)
}

/// # 新增时封存三套口令
///
/// 挂在 `before_add` 上：钩子在同一个事务里、`validate` 之前执行，
/// 生成值本身仍然要过校验（长度 64 / 组合码长度 6）。
///
/// ## 参数
/// * `dto` - 新增请求
/// * `_db` - 事务连接（本钩子不查库，保留参数是为了对上框架的钩子签名）
#[allow(clippy::result_large_err)]
pub async fn seal_passwords_on_add<C>(
    mut dto: AdmUserAddDto,
    _db: &C,
) -> Result<AdmUserAddDto, SvcError>
where
    C: ConnectionTrait,
{
    reject_manual_lock(dto.locked)?;
    let (login_pswd, login_pswd_salt) =
        seal_pswd_pair(dto.login_pswd.take(), dto.login_pswd_salt.take())?;
    // 留空不再是错误：库列 NOT NULL，先塞一条临时随机口令保证账号可用，
    // 页面在 afterCreate 里调 init-password 按规则真正生成并把明文交给管理员。
    // 临时值也按两级摘要落库，不存在「明文/一次摘要直接进库」的窗口。
    let (login_pswd, login_pswd_salt) = match (login_pswd, login_pswd_salt) {
        (Some(pswd), Some(salt)) => (pswd, salt),
        _ => {
            let temp = InitPasswordRule::load().random();
            let salt = AdmPasswordUtils::gen_salt();
            // 留空创建出来的账号随后会被 init-password 覆盖；先标记成初始口令，
            // 万一页面中断，用户也不会以为自己已经设过正式口令。
            // 管理员显式填了口令时不能打这个标记，否则会被强制改一次。
            dto.login_pswd_default = Some(true);
            (AdmPasswordUtils::seal(&sm3_hex(&temp), &salt), salt)
        }
    };
    dto.login_pswd = Some(login_pswd);
    dto.login_pswd_salt = Some(login_pswd_salt);

    // 审核 / 支付口令允许留空，但列是 NOT NULL：新增时用空串占位，
    // 表示「能力尚未启用」，与「没传所以保留原值」区分开
    let (audit_pswd, audit_pswd_salt) =
        seal_pswd_pair(dto.audit_pswd.take(), dto.audit_pswd_salt.take())?;
    dto.audit_pswd = Some(audit_pswd.unwrap_or_default());
    dto.audit_pswd_salt = Some(audit_pswd_salt.unwrap_or_default());

    let (pay_pswd, pay_pswd_salt) = seal_pswd_pair(dto.pay_pswd.take(), dto.pay_pswd_salt.take())?;
    dto.pay_pswd = Some(pay_pswd.unwrap_or_default());
    dto.pay_pswd_salt = Some(pay_pswd_salt.unwrap_or_default());

    Ok(dto)
}

/// 初始密码生成方式白名单，与前端选项一一对应
const INIT_PASSWORD_MODES: [&str; 8] = [
    "fixed",
    "random",
    "login_name",
    "mobile_last",
    "person_code",
    "id_card_last",
    "pinyin",
    "template",
];
/// 随机字符集白名单
const INIT_PASSWORD_CHARSETS: [&str; 6] =
    ["digit", "lower", "upper", "alpha", "alnum", "alnum_symbol"];

impl AdmUserSvc {
    /// # 读取初始密码生成规则
    pub async fn init_password_rule() -> Result<Ro<AdmInitPasswordRuleVo>, SvcError> {
        Ok(Ro::success("查询成功".to_string())
            .extra(Some(Self::rule_vo(&InitPasswordRule::load()))))
    }

    /// # 保存初始密码生成规则
    ///
    /// 六个字段分别 upsert 到 `adm_option`，写完立即刷新本进程快照，
    /// 下一次新建/重置就按新规则生效。
    #[allow(clippy::result_large_err)]
    pub async fn save_init_password_rule(
        dto: AdmInitPasswordRuleDto,
        operator_id: u64,
    ) -> Result<Ro<AdmInitPasswordRuleVo>, SvcError> {
        if !INIT_PASSWORD_MODES.contains(&dto.mode.trim()) {
            return Err(invalid_rule("生成方式不在支持的范围内"));
        }
        if !INIT_PASSWORD_CHARSETS.contains(&dto.charset.trim()) {
            return Err(invalid_rule("随机字符集不在支持的范围内"));
        }
        if !(1..=64).contains(&dto.length) {
            return Err(invalid_rule("随机口令长度需在 1~64 之间"));
        }
        if dto.suffix_len > 32 {
            return Err(invalid_rule("派生口令截取位数需在 0~32 之间"));
        }
        if dto.fixed.trim().is_empty() {
            return Err(invalid_rule("固定初始口令不能为空"));
        }
        if dto.template.trim().is_empty() || dto.template.chars().count() > 200 {
            return Err(invalid_rule("自定义模板需在 1~200 字符之间"));
        }

        let items: [(&str, &str, String, &str); 6] = [
            (
                OPTION_INIT_PASSWORD_MODE,
                "初始密码生成方式",
                dto.mode.trim().to_string(),
                "八种生成方式之一",
            ),
            (
                OPTION_INIT_PASSWORD_FIXED,
                "固定初始口令",
                dto.fixed.trim().to_string(),
                "mode=fixed 时使用；页面中可见明文",
            ),
            (
                OPTION_INIT_PASSWORD_LENGTH,
                "随机初始口令长度",
                dto.length.to_string(),
                "mode=random 时生效，1~64",
            ),
            (
                OPTION_INIT_PASSWORD_CHARSET,
                "随机初始口令字符集",
                dto.charset.trim().to_string(),
                "digit/lower/upper/alpha/alnum/alnum_symbol",
            ),
            (
                OPTION_INIT_PASSWORD_SUFFIX_LEN,
                "派生口令截取位数",
                dto.suffix_len.to_string(),
                "派生截取位数 / 随机尾巴位数，0~32",
            ),
            (
                OPTION_INIT_PASSWORD_TEMPLATE,
                "自定义初始口令模板",
                dto.template.trim().to_string(),
                "mode=template 时生效",
            ),
        ];
        let db = get_db_conn()?;
        let now = now_ms() as i64;
        for (code, name, value, remark) in items {
            Self::upsert_option(code, name, &value, remark, operator_id, now, db.as_ref()).await?;
        }
        refresh_adm_option_cache().await;
        Ok(Ro::success("已保存".to_string()).extra(Some(Self::rule_vo(&InitPasswordRule::load()))))
    }

    /// # 按当前规则生成并设置初始口令
    ///
    /// 明文只随响应回一次；落库的是两级 SM3 摘要，`login_pswd_default` 置为 true，
    /// 用户下次登录会被要求修改。
    #[allow(clippy::result_large_err)]
    pub async fn generate_init_password(
        user_id: u64,
        operator_id: u64,
    ) -> Result<Ro<AdmInitPasswordVo>, SvcError> {
        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;
        let person = match user.person_id {
            Some(id) => adm_person::Entity::find_by_id(id)
                .one(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?,
            None => None,
        };

        let rule = InitPasswordRule::load();
        let ctx = InitPasswordContext {
            login_name: user.name.clone(),
            nick_name: user.nick_name.clone(),
            mobile: user
                .mobile
                .clone()
                .or_else(|| person.as_ref().and_then(|p| p.mobile.clone())),
            id_card: user
                .id_card
                .clone()
                .or_else(|| person.as_ref().and_then(|p| p.id_card.clone())),
            person_code: person.as_ref().and_then(|p| p.code.clone()),
            pinyin: person.as_ref().and_then(|p| p.name_pinyin_abbr.clone()),
            user_id,
        };
        let plain = rule.generate(&ctx);
        let salt = AdmPasswordUtils::gen_salt();
        let sealed = AdmPasswordUtils::seal(&sm3_hex(&plain), &salt);

        let mut active: adm_user::ActiveModel = user.into();
        active.login_pswd = Set(sealed);
        active.login_pswd_salt = Set(salt);
        active.login_pswd_default = Set(true);
        active.updater_id = Set(operator_id as i64);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db.as_ref()).await?;

        Ok(
            Ro::success("初始口令已生成".to_string()).extra(Some(AdmInitPasswordVo {
                user_id: U64(user_id),
                password: plain,
                mode: rule.mode,
            })),
        )
    }

    /// # 重置登录口令（按当前初始密码规则生成）
    pub async fn reset_password(
        user_id: u64,
        operator_id: u64,
    ) -> Result<Ro<AdmInitPasswordVo>, SvcError> {
        Self::generate_init_password(user_id, operator_id).await
    }

    /// # 把规则转成页面 VO
    fn rule_vo(rule: &InitPasswordRule) -> AdmInitPasswordRuleVo {
        AdmInitPasswordRuleVo {
            mode: rule.mode.clone(),
            fixed: rule.fixed.clone(),
            length: U64(rule.length),
            charset: rule.charset.clone(),
            suffix_len: U64(rule.suffix_len),
            template: rule.template.clone(),
        }
    }

    /// # 按 code upsert 一个选项行
    async fn upsert_option<C>(
        code: &str,
        name: &str,
        value: &str,
        remark: &str,
        operator_id: u64,
        now: i64,
        db: &C,
    ) -> Result<(), SvcError>
    where
        C: ConnectionTrait,
    {
        let existing = adm_option::Entity::find()
            .filter(adm_option::Column::Code.eq(code))
            .one(db)
            .await
            .map_err(DaoError::parse_db_err)?;
        match existing {
            Some(row) => {
                let mut active: adm_option::ActiveModel = row.into();
                active.value = Set(value.to_string());
                active.updater_id = Set(operator_id as i64);
                active.update_ms = ActiveValue::NotSet;
                AdmOptionDao::update(active, db).await?;
            }
            None => {
                let active = adm_option::ActiveModel {
                    id: ActiveValue::NotSet,
                    code: Set(code.to_string()),
                    name: Set(name.to_string()),
                    value: Set(value.to_string()),
                    remark: Set(if remark.is_empty() {
                        None
                    } else {
                        Some(remark.to_string())
                    }),
                    creater_id: Set(operator_id as i64),
                    create_ms: Set(now),
                    updater_id: Set(operator_id as i64),
                    update_ms: Set(now),
                };
                AdmOptionDao::insert(active, db).await?;
            }
        }
        Ok(())
    }

    /// # 手工解锁账号
    ///
    /// 管理端只允许解锁、不允许加锁；解锁必须给出原因，写入 `adm_lock_log.unlock_reason`。
    ///
    /// ## 参数
    /// * `user_id` - 被解锁的用户 ID
    /// * `unlock_reason` - 解锁原因，必填（1~100 字）
    /// * `operator_id` - 执行解锁的当前用户 ID（写审计列）
    ///
    /// ## 返回
    /// * `Ok(Ro<()>)` - 解锁成功；账号本来未锁定时返回提示，不重复写流水
    /// * `Err(SvcError)` - 原因为空 / 超长、用户不存在或数据库故障
    #[allow(clippy::result_large_err)]
    pub async fn unlock(
        user_id: u64,
        unlock_reason: String,
        operator_id: u64,
    ) -> Result<Ro<()>, SvcError> {
        let reason = unlock_reason.trim().to_string();
        if reason.is_empty() {
            return Err(invalid_unlock_reason("解锁原因不能为空"));
        }
        if reason.chars().count() > 100 {
            return Err(invalid_unlock_reason("解锁原因不能超过 100 个字符"));
        }

        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;
        if !user.locked {
            return Ok(Ro::warn("账号未锁定，无需解锁".to_string()));
        }

        let now = now_ms() as i64;
        let tx = begin_transaction(db.as_ref()).await?;

        let mut active: adm_user::ActiveModel = user.clone().into();
        active.locked = Set(false);
        active.lock_until_ms = Set(None);
        active.fail_count = Set(0);
        active.updater_id = Set(operator_id as i64);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, &tx).await?;

        // 定时锁会有未解开的流水，把解锁时间与原因回填到同一行；
        // 没有流水的锁定（如历史脏数据）只解账号，不凭空补一条记录。
        let pending = adm_lock_log::Entity::find()
            .filter(adm_lock_log::Column::UserId.eq(user.id))
            .filter(adm_lock_log::Column::UnlockMs.is_null())
            .order_by_desc(adm_lock_log::Column::LockMs)
            .one(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        if let Some(log) = pending {
            let mut active: adm_lock_log::ActiveModel = log.into();
            active.unlock_ms = Set(Some(now));
            active.unlock_reason = Set(Some(reason));
            active.updater_id = Set(operator_id as i64);
            active.update_ms = ActiveValue::NotSet;
            AdmLockLogDao::update(active, &tx).await?;
        }

        commit_transaction(tx).await?;
        Ok(Ro::success("账号已解锁".to_string()))
    }

    /// # 保存账号专属会话有效期
    ///
    /// 硬上限与空闲超时按账号覆盖：传 `None`（或 0）清空对应覆盖、回落全局默认；
    /// 传正整数毫秒为该账号单独指定。改配置只对下次登录签发的令牌生效，已在线会话
    /// 仍按旧令牌的 `exp` 走到期。
    #[allow(clippy::result_large_err)]
    pub async fn save_session_ttl(
        user_id: u64,
        ttl_ms: Option<u64>,
        idle_ms: Option<u64>,
        operator_id: u64,
    ) -> Result<Ro<()>, SvcError> {
        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;

        let mut active: adm_user::ActiveModel = user.into();
        active.session_ttl_ms = Set(ttl_ms.filter(|v| *v > 0).map(|v| v as i64));
        active.session_idle_ms = Set(idle_ms.filter(|v| *v > 0).map(|v| v as i64));
        active.updater_id = Set(operator_id as i64);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db.as_ref()).await?;

        Ok(Ro::success("已保存账号会话有效期".to_string()))
    }

    /// # 批量启用 / 停用账号
    ///
    /// 只改 `enabled` 列，不触碰口令、锁定与角色绑定；停用后已有会话在后续请求
    /// 校验 `enabled` 时立即失效。当前操作者不能被批量停用，避免把自己锁在门外。
    #[allow(clippy::result_large_err)]
    pub async fn batch_set_enabled(
        dto: AdmUserBatchEnabledDto,
        operator_id: u64,
    ) -> Result<Ro<AdmUserBatchEnabledVo>, SvcError> {
        if dto.ids.is_empty() {
            return Err(invalid_batch_ids("请先选择要操作的账号"));
        }
        if dto.ids.len() > 500 {
            return Err(invalid_batch_ids("单次最多操作 500 个账号"));
        }
        let ids = parse_batch_user_ids(&dto.ids)?;
        if !dto.enabled && ids.contains(&(operator_id as i64)) {
            return Err(invalid_batch_ids("不能停用当前登录账号"));
        }
        let db = get_db_conn()?;
        // 批量写走裸 `update_many`，必须显式叠加与列表同一份数据范围条件，
        // 否则组织级/领域级管理员可以拿接口操作可见范围外的账号。先在事务里
        // 读出范围内目标行，再按「状态确实不同」过滤，保证返回值是真实变更数。
        let scoped = data_scope_condition(
            "adm_user",
            Condition::all().add(adm_user::Column::Id.is_in(ids)),
        );
        let tx = begin_transaction(db.as_ref()).await?;
        let targets: Vec<adm_user::Model> = adm_user::Entity::find()
            .filter(scoped.clone())
            .all(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let updated = if targets.iter().any(|user| user.enabled != dto.enabled) {
            adm_user::Entity::update_many()
                .col_expr(
                    adm_user::Column::Enabled,
                    sea_orm::sea_query::Expr::value(dto.enabled),
                )
                .col_expr(
                    adm_user::Column::UpdaterId,
                    sea_orm::sea_query::Expr::value(operator_id as i64),
                )
                .col_expr(
                    adm_user::Column::UpdateMs,
                    sea_orm::sea_query::Expr::value(now_ms() as i64),
                )
                .filter(scoped)
                .filter(adm_user::Column::Enabled.ne(dto.enabled))
                .exec(&tx)
                .await
                .map_err(DaoError::parse_db_err)?
                .rows_affected
        } else {
            0
        };
        commit_transaction(tx).await?;
        if !dto.enabled {
            // 停用后必须立刻删掉网关校验依赖的活跃会话键，旧令牌不能继续用。
            for user in &targets {
                if let Err(error) = AdmTokenUtils::revoke_all(user.id as u64).await {
                    tracing::warn!("批量停用账号 {} 后撤销会话失败: {error}", user.id);
                }
            }
        }
        Ok(Ro::success(
            if dto.enabled {
                "账号已批量启用"
            } else {
                "账号已批量停用"
            }
            .to_string(),
        )
        .extra(Some(AdmUserBatchEnabledVo { updated })))
    }
}

/// 解析并去重批量启停的账号 ID：只收正整数字符串，重复项保留首次出现顺序。
fn parse_batch_user_ids(raw_ids: &[String]) -> Result<Vec<i64>, SvcError> {
    let mut ids = Vec::with_capacity(raw_ids.len());
    let mut seen = std::collections::HashSet::new();
    for raw in raw_ids {
        let id = raw
            .trim()
            .parse::<u64>()
            .map_err(|_| invalid_batch_ids(format!("账号 ID 不合法：{raw}")))?;
        if id == 0 {
            return Err(invalid_batch_ids("账号 ID 不合法：0"));
        }
        if seen.insert(id) {
            ids.push(id as i64);
        }
    }
    Ok(ids)
}

fn invalid_batch_ids(message: impl Into<String>) -> SvcError {
    let mut error = ValidationError::new("invalid_batch_ids");
    error.message = Some(Cow::Owned(message.into()));
    SvcError::Validation(error)
}

/// # 初始密码规则不合法
fn invalid_rule(message: &str) -> SvcError {
    let mut error = ValidationError::new("invalid_init_password_rule");
    error.message = Some(Cow::Owned(message.to_string()));
    SvcError::Validation(error)
}

/// # 解锁原因不合法
fn invalid_unlock_reason(message: &str) -> SvcError {
    let mut error = ValidationError::new("invalid_unlock_reason");
    error.message = Some(Cow::Owned(message.to_string()));
    SvcError::Validation(error)
}

/// # 拒绝手工加锁
///
/// 锁定只能由登录失败次数达到阈值触发；管理端写入接口只接受 `locked=false`（解锁走专用接口）。
fn reject_manual_lock(locked: Option<bool>) -> Result<(), SvcError> {
    if locked == Some(true) {
        let mut error = ValidationError::new("manual_lock_forbidden");
        error.message = Some(Cow::Owned(
            "不能手工锁定账号，锁定只能由登录失败次数达到阈值触发".to_string(),
        ));
        return Err(SvcError::Validation(error));
    }
    Ok(())
}

/// # 修改时封存三套口令
///
/// 没传口令的字段保持 `None`，DAO 不会写这两列，库里的口令原样保留。
#[allow(clippy::result_large_err)]
pub async fn seal_passwords_on_modify<C>(
    mut dto: AdmUserModifyDto,
    _db: &C,
) -> Result<AdmUserModifyDto, SvcError>
where
    C: ConnectionTrait,
{
    reject_manual_lock(dto.locked)?;
    dto.id_card = normalize_id_card(dto.id_card)?;
    (dto.login_pswd, dto.login_pswd_salt) = seal_pswd_pair(dto.login_pswd, dto.login_pswd_salt)?;
    (dto.audit_pswd, dto.audit_pswd_salt) = seal_pswd_pair(dto.audit_pswd, dto.audit_pswd_salt)?;
    (dto.pay_pswd, dto.pay_pswd_salt) = seal_pswd_pair(dto.pay_pswd, dto.pay_pswd_salt)?;
    Ok(dto)
}

/// # 保存（upsert）时封存三套口令
///
/// `save` 的钩子不带连接（框架给的签名如此），本钩子也不需要。
#[allow(clippy::result_large_err)]
pub async fn seal_passwords_on_save(mut dto: AdmUserSaveDto) -> Result<AdmUserSaveDto, SvcError> {
    reject_manual_lock(dto.locked)?;
    dto.id_card = normalize_id_card(dto.id_card)?;
    (dto.login_pswd, dto.login_pswd_salt) = seal_pswd_pair(dto.login_pswd, dto.login_pswd_salt)?;
    (dto.audit_pswd, dto.audit_pswd_salt) = seal_pswd_pair(dto.audit_pswd, dto.audit_pswd_salt)?;
    (dto.pay_pswd, dto.pay_pswd_salt) = seal_pswd_pair(dto.pay_pswd, dto.pay_pswd_salt)?;
    Ok(dto)
}

/// # 同步用户前处理身份证
///
/// 旧 ADM 里有三类人：身份证合法、身份证校验位不对、压根没有身份证。前一类
/// 原样迁入；后两类**不能因为一张身份证就把账号卡在死信里**，按下面的口径降级：
///
/// - `id_card` 置空（`Some(None)`）：脏号码不许进库，`adm_user.id_card` 还挂着
///   唯一约束和 `is_id_card_cn` 域校验；
/// - `real_name` 一起置空：`ck_adm_user_real_name_paired` 要求姓名与身份证成对，
///   只留姓名会直接撞约束；
/// - `person_id` 置空：人员档案只收身份证合格的人（见 syn 侧 `ADM -> admrs person`
///   的 guard），这里再回指一个不存在或已被跳过的人员就是 FK 违例；
/// - 姓名挪进 `nick_name`（仅当源端没给昵称）：登录名是拼音/工号，界面上没昵称
///   就只剩一串字母，人认不出来。
///
/// 这三条都是「宁可少一份实名，也不能少一个账号」的取舍，写在这里而不是 DTO 上，
/// 是因为 add / modify / save 三个入口要保持严格校验，只有 CDC 复制口需要软化。
#[allow(clippy::result_large_err)]
pub async fn validate_user_id_card_on_sync<C>(
    mut dto: AdmUserSyncDto,
    _db: &C,
) -> Result<AdmUserSyncDto, SvcError>
where
    C: ConnectionTrait,
{
    let incoming_name = dto
        .real_name
        .clone()
        .flatten()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());

    match normalize_id_card(dto.id_card.clone()) {
        // 号码合格：原样落库，人员档案正常关联
        Ok(Some(Some(id_card))) => {
            dto.id_card = Some(Some(id_card));
        }
        // 源端没有身份证：只保留账号
        Ok(other) => {
            dto.id_card = other;
            degrade_to_account_only(&mut dto, incoming_name);
        }
        // 号码不合格：丢掉号码，只保留账号
        Err(_) => {
            dto.id_card = Some(None);
            degrade_to_account_only(&mut dto, incoming_name);
        }
    }

    Ok(dto)
}

/// # 把一条「实名不全」的同步记录降级成纯账号
///
/// 清掉姓名与人员关联，并把姓名顶到昵称上（昵称留空才顶，不覆盖源端昵称）。
fn degrade_to_account_only(dto: &mut AdmUserSyncDto, name: Option<String>) {
    dto.real_name = Some(None);
    dto.person_id = Some(None);

    let nick_blank = dto
        .nick_name
        .as_ref()
        .map(|nick| nick.as_ref().map(|v| v.trim().is_empty()).unwrap_or(true))
        .unwrap_or(true);
    if nick_blank {
        if let Some(name) = name {
            dto.nick_name = Some(Some(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_ids_are_parsed_and_deduplicated() {
        let ids = parse_batch_user_ids(&[
            " 1001 ".to_string(),
            "1002".to_string(),
            "1001".to_string(),
        ])
        .unwrap();
        assert_eq!(ids, vec![1001, 1002]);
    }

    #[test]
    fn batch_ids_reject_zero_and_non_numeric() {
        for bad in ["0", "-1", "abc", "", "1.5"] {
            let error = parse_batch_user_ids(&[bad.to_string()]).unwrap_err();
            assert!(matches!(error, SvcError::Validation(_)), "{bad} 应被校验拒绝");
        }
    }
}
