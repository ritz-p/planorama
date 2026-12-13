use crate::model::ResourceRole;

pub(crate) fn classify_entity(entity: &crate::model::TerraformEntity) -> ResourceRole {
    if crate::provider::additional::service(&entity.provider, entity.mode, &entity.resource_type)
        .is_some()
    {
        return ResourceRole::Node;
    }
    if let Some(role) = crate::provider::google::role(entity) {
        return role;
    }
    if crate::provider::azurerm::extended::drawing(entity).is_some() {
        return ResourceRole::Node;
    }
    if let Some(role) = crate::provider::azurerm::role(entity) {
        return role;
    }
    if entity.mode == crate::model::EntityMode::Managed
        && entity.provider.source() == Some(crate::provider::kubernetes::PROVIDER)
    {
        return crate::provider::kubernetes::resource_type(&entity.resource_type)
            .map_or(ResourceRole::Unknown, |ty| ty.role);
    }
    if entity.provider.is_cloudflare() {
        crate::provider::cloudflare::classify(&entity.resource_type, entity.mode)
    } else if crate::provider::aws::organizations::unsupported_data(
        &entity.provider,
        &entity.resource_type,
        entity.mode,
    ) {
        ResourceRole::Unknown
    } else if entity.provider.is_aws() && entity.mode == crate::model::EntityMode::Data {
        crate::provider::aws::data_role(&entity.resource_type)
    } else {
        classify(&entity.provider, &entity.resource_type)
    }
}

#[cfg(test)]
#[path = "../tests/unit/classification.rs"]
mod tests;

pub(crate) fn classify(
    provider: &crate::model::ProviderIdentity,
    resource_type: &str,
) -> ResourceRole {
    crate::provider::classify(provider, resource_type)
}
