output "signing_account" {
  description = "Artifact Signing account values consumed by cargo-dist."
  value = {
    endpoint = azurerm_trusted_signing_account.release.account_uri
    name     = azurerm_trusted_signing_account.release.name
  }
}

output "release_signer_client_id" {
  description = "Client ID written to the GitHub release environment."
  value       = azurerm_user_assigned_identity.release_signer.client_id
}

output "certificate_profiles" {
  description = "Created profiles. Empty until identity_validation_id is supplied."
  value = {
    for key, profile in azapi_resource.certificate_profile : key => {
      id   = profile.id
      name = local.certificate_profiles[key].name
      type = local.certificate_profiles[key].profile_type
    }
  }
}

output "cargo_dist_test_configuration" {
  description = "Values for the cargo-dist PublicTrustTest signing configuration. Null until the profile exists."
  value = contains(keys(azapi_resource.certificate_profile), "test") ? {
    endpoint                 = azurerm_trusted_signing_account.release.account_uri
    account-name             = azurerm_trusted_signing_account.release.name
    certificate-profile-name = local.certificate_profiles.test.name
  } : null
}

output "cargo_dist_production_configuration" {
  description = "Values for the cargo-dist PublicTrust signing configuration. Null until the profile exists."
  value = contains(keys(azapi_resource.certificate_profile), "production") ? {
    endpoint                 = azurerm_trusted_signing_account.release.account_uri
    account-name             = azurerm_trusted_signing_account.release.name
    certificate-profile-name = local.certificate_profiles.production.name
  } : null
}
