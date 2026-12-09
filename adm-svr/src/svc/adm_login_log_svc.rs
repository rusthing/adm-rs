use crate::dao::{
    AdmOrgDao, AdmOrgUserDao, AdmPersonDao, AdmRealmDao, AdmRealmOrgDao, AdmRealmUserDao,
    AdmUserDao,
};
use crate::mo::{
    adm_org, adm_org_user, adm_person, adm_realm, adm_realm_org, adm_realm_user, adm_user,
};
use crate::vo::{
    AdmLoginOrgOptionVo, AdmLoginOrgUserOptionVo, AdmLoginPersonOptionVo, AdmLoginRealmOptionVo,
    AdmLoginRealmOrgOptionVo, AdmLoginRealmUserOptionVo, AdmLoginUserDirectoryVo,
    AdmLoginUserOptionVo,
};
use robotech::macros::svc;
use sea_orm::Condition;

/// # 登录日志服务
///
/// 日志主体由框架生成只读查询；用户目录是登录日志页的最小展示投影。
#[svc]
pub struct AdmLoginLogSvc;

impl AdmLoginLogSvc {
    /// 用户选择器与人员列所需的最小目录。
    ///
    /// 各实体继续走 DAO 的数据范围策略；这里只裁剪响应字段，不绕过可见范围。
    pub async fn user_directory() -> Result<AdmLoginUserDirectoryVo, SvcError> {
        let db = robotech::db::get_db_conn()?;
        let users = AdmUserDao::list_by_condition::<_, adm_user::Model>(
            sea_orm::Condition::all(),
            &Some("name:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let persons = AdmPersonDao::list_by_condition::<_, adm_person::Model>(
            sea_orm::Condition::all(),
            &Some("name_pinyin_abbr:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let realms = AdmRealmDao::list_by_condition::<_, adm_realm::Model>(
            sea_orm::Condition::all(),
            &Some("sort_order:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let orgs = AdmOrgDao::list_by_condition::<_, adm_org::Model>(
            sea_orm::Condition::all(),
            &Some("tree_code:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let realm_users = AdmRealmUserDao::list_by_condition::<_, adm_realm_user::Model>(
            Condition::all(),
            &Some("id:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let realm_orgs = AdmRealmOrgDao::list_by_condition::<_, adm_realm_org::Model>(
            Condition::all(),
            &Some("id:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        let org_users = AdmOrgUserDao::list_by_condition::<_, adm_org_user::Model>(
            Condition::all(),
            &Some("id:asc".to_string()),
            db.as_ref(),
        )
        .await?;

        Ok(AdmLoginUserDirectoryVo {
            users: users
                .into_iter()
                .map(|row| AdmLoginUserOptionVo {
                    id: row.id.into(),
                    person_id: row.person_id.map(Into::into),
                    name: row.name,
                    nick_name: row.nick_name,
                    enabled: row.enabled,
                })
                .collect(),
            persons: persons
                .into_iter()
                .map(|row| AdmLoginPersonOptionVo {
                    id: row.id.into(),
                    name: row.name,
                    code: row.code,
                })
                .collect(),
            realms: realms
                .into_iter()
                .map(|row| AdmLoginRealmOptionVo {
                    id: row.id.into(),
                    name: row.name,
                })
                .collect(),
            orgs: orgs
                .into_iter()
                .map(|row| AdmLoginOrgOptionVo {
                    id: row.id.into(),
                    name: row.name,
                    tree_code: row.tree_code,
                })
                .collect(),
            realm_users: realm_users
                .into_iter()
                .map(|row| AdmLoginRealmUserOptionVo {
                    realm_id: row.realm_id.into(),
                    user_id: row.user_id.into(),
                })
                .collect(),
            realm_orgs: realm_orgs
                .into_iter()
                .map(|row| AdmLoginRealmOrgOptionVo {
                    realm_id: row.realm_id.into(),
                    org_id: row.org_id.into(),
                })
                .collect(),
            org_users: org_users
                .into_iter()
                .map(|row| AdmLoginOrgUserOptionVo {
                    realm_id: row.realm_id.into(),
                    org_id: row.org_id.into(),
                    user_id: row.user_id.into(),
                })
                .collect(),
        })
    }
}
