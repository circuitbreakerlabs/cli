data "azurerm_client_config" "current" {}

data "azurerm_resource_group" "signing" {
  name = var.signing_resource_group_name
}

locals {
  subscription_suffix  = substr(md5(data.azurerm_client_config.current.subscription_id), 0, 8)
  signing_account_name = "cblcli${local.subscription_suffix}"

  certificate_profiles = trimspace(var.identity_validation_id) == "" ? {} : {
    test = {
      name         = "${var.name_prefix}-test"
      profile_type = "PublicTrustTest"
    }
    production = {
      name         = "${var.name_prefix}-production"
      profile_type = "PublicTrust"
    }
  }

  common_tags = {
    managed-by = "opentofu"
    repository = "${var.github_owner}/${var.github_repository}"
  }
}

resource "azurerm_user_assigned_identity" "release_signer" {
  name                = "${var.name_prefix}-release-signer"
  resource_group_name = data.azurerm_resource_group.signing.name
  location            = var.location
  tags                = local.common_tags

  lifecycle {
    prevent_destroy = true
  }
}

resource "azurerm_federated_identity_credential" "release" {
  name                      = "github-release"
  user_assigned_identity_id = azurerm_user_assigned_identity.release_signer.id
  issuer                    = "https://token.actions.githubusercontent.com"
  subject                   = "repo:${var.github_owner}/${var.github_repository}:environment:release"
  audience                  = ["api://AzureADTokenExchange"]
}

resource "azurerm_trusted_signing_account" "release" {
  name                = local.signing_account_name
  resource_group_name = data.azurerm_resource_group.signing.name
  location            = var.location
  sku_name            = "Basic"
  tags                = local.common_tags

  lifecycle {
    prevent_destroy = true
  }
}

resource "azapi_resource" "certificate_profile" {
  for_each = local.certificate_profiles

  type      = "Microsoft.CodeSigning/codeSigningAccounts/certificateProfiles@2025-10-13"
  name      = each.value.name
  parent_id = azurerm_trusted_signing_account.release.id

  body = {
    properties = {
      identityValidationId = trimspace(var.identity_validation_id)
      includeCity          = false
      includeCountry       = false
      includePostalCode    = false
      includeState         = false
      includeStreetAddress = false
      profileType          = each.value.profile_type
    }
  }

  lifecycle {
    prevent_destroy = true
  }
}

resource "azurerm_role_assignment" "profile_signer" {
  for_each = azapi_resource.certificate_profile

  scope                            = each.value.id
  role_definition_name             = "Artifact Signing Certificate Profile Signer"
  principal_id                     = azurerm_user_assigned_identity.release_signer.principal_id
  principal_type                   = "ServicePrincipal"
  skip_service_principal_aad_check = true
}

resource "github_repository_environment" "release" {
  repository  = var.github_repository
  environment = "release"

  deployment_branch_policy {
    protected_branches     = false
    custom_branch_policies = true
  }

  lifecycle {
    prevent_destroy = true
  }
}

resource "github_repository_environment_deployment_policy" "release_tags" {
  repository  = var.github_repository
  environment = github_repository_environment.release.environment
  tag_pattern = "v*"
}

locals {
  release_environment_secrets = {
    AZURE_CLIENT_ID       = azurerm_user_assigned_identity.release_signer.client_id
    AZURE_TENANT_ID       = data.azurerm_client_config.current.tenant_id
    AZURE_SUBSCRIPTION_ID = data.azurerm_client_config.current.subscription_id
  }
}

resource "github_actions_environment_secret" "release" {
  for_each = local.release_environment_secrets

  repository  = var.github_repository
  environment = github_repository_environment.release.environment
  secret_name = each.key
  value       = each.value
}
