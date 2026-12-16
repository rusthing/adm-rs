use robotech::macros::api_doc;

/// 应用访问认证与个人凭证接口文档。
#[api_doc(
    admin_status,
    save_config,
    save_shared,
    save_shared_v2,
    my_status,
    save_my,
    save_my_v2,
    delete_my,
    delete_my_v2
)]
pub struct AdmAppAccessApiDoc;

#[cfg(test)]
mod tests {
    use super::AdmAppAccessApiDoc;
    use utoipa::OpenApi;

    #[test]
    fn my_status_doc_declares_status_and_legacy_variants() {
        let doc = AdmAppAccessApiDoc::openapi();
        let operation = doc
            .paths
            .paths
            .get("/adm/my/app-access")
            .and_then(|item| item.get.as_ref())
            .expect("my-status GET operation");
        let legacy = operation
            .parameters
            .as_ref()
            .and_then(|params| {
                params.iter().find_map(|param| match param {
                    utoipa::openapi::RefOr::T(param) if param.name == "legacy" => Some(param),
                    _ => None,
                })
            })
            .expect("legacy query parameter");
        let schema = legacy.schema.as_ref().expect("legacy parameter schema");
        assert!(
            matches!(schema, utoipa::openapi::RefOr::T(utoipa::openapi::schema::Schema::Object(object)) if matches!(object.schema_type, utoipa::openapi::schema::SchemaType::Type(utoipa::openapi::schema::Type::String))),
            "legacy 运行时接受 1/true 字符串，不应声明为 bool"
        );

        let reference = operation
            .responses
            .responses
            .get("200")
            .and_then(|response| match response {
                utoipa::openapi::RefOr::T(response) => Some(response),
                utoipa::openapi::RefOr::Ref(_) => None,
            })
            .and_then(|response| response.content.get("application/json"))
            .and_then(|content| match content {
                utoipa::openapi::RefOr::T(content) => content.schema.as_ref(),
                utoipa::openapi::RefOr::Ref(_) => None,
            })
            .expect("200 JSON schema");
        let schema_name = match reference {
            utoipa::openapi::RefOr::Ref(reference) => reference.ref_location.rsplit('/').next(),
            utoipa::openapi::RefOr::T(_) => None,
        };
        assert_eq!(schema_name, Some("Ro_AdmMyAppAccessData"));

        let components = doc.components.expect("OpenAPI components");
        let data = components
            .schemas
            .get("AdmMyAppAccessData")
            .expect("AdmMyAppAccessData schema");
        let data_json = serde_json::to_value(data).expect("serialize data schema");
        let one_of = data_json
            .get("oneOf")
            .and_then(|value| value.as_array())
            .unwrap_or_else(|| panic!("expected oneOf: {data_json}"));
        let variants = serde_json::to_string(one_of).expect("serialize oneOf");
        assert!(
            variants.contains("AdmAppAuthStatusVo"),
            "状态变体必须引用状态 VO：{variants}"
        );
        assert!(
            variants.contains("AdmLegacyPersonalCredentialVo"),
            "legacy 数组变体必须引用遗留凭证 VO：{variants}"
        );
        assert!(
            one_of
                .iter()
                .any(|variant| variant.get("type").and_then(|kind| kind.as_str()) == Some("array")),
            "legacy 必须是数组：{variants}"
        );
        assert!(
            components
                .schemas
                .contains_key("AdmLegacyPersonalCredentialVo")
        );
    }
}
