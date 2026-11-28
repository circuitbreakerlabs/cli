#!/usr/bin/env bash

set -euo pipefail

readonly GITHUB_OIDC_ISSUER="https://token.actions.githubusercontent.com"
readonly GITHUB_OIDC_AUDIENCE="api://AzureADTokenExchange"

fail() {
  echo "error: $*" >&2
  exit 1
}

progress() {
  echo "==> $*" >&2
}

require_command() {
  command -v "$1" >/dev/null 2>&1 || fail "required command '$1' was not found"
}

ensure_role_assignment() {
  local principal_id="$1"
  local role_name="$2"
  local scope="$3"
  local assignment_count

  assignment_count="$(
    az role assignment list \
      --subscription "$subscription_id" \
      --assignee-object-id "$principal_id" \
      --fill-principal-name false \
      --role "$role_name" \
      --scope "$scope" \
      --query "length(@)" \
      --output tsv \
      --only-show-errors
  )"

  if [[ "$assignment_count" == "0" ]]; then
    progress "Granting '$role_name' on $scope"
    az role assignment create \
      --subscription "$subscription_id" \
      --assignee-object-id "$principal_id" \
      --assignee-principal-type ServicePrincipal \
      --role "$role_name" \
      --scope "$scope" \
      --output none \
      --only-show-errors
  else
    progress "Role '$role_name' already granted on $scope"
  fi
}

require_command az
require_command md5sum

az account show --output none --only-show-errors 2>/dev/null ||
  fail "no active Azure CLI session; run 'az login' first"

subscription_id="${AZURE_SUBSCRIPTION_ID:-$(az account show --query id --output tsv --only-show-errors)}"
tenant_id="$(az account show --subscription "$subscription_id" --query tenantId --output tsv --only-show-errors)"
subscription_suffix="$(printf '%s' "$subscription_id" | md5sum | cut -c1-8)"

azure_location="${AZURE_LOCATION:-eastus}"
state_resource_group="${STATE_RESOURCE_GROUP:-cbl-cli-terraform}"
signing_resource_group="${SIGNING_RESOURCE_GROUP:-cbl-cli-signing}"
state_storage_account="${STATE_STORAGE_ACCOUNT:-cblclitf${subscription_suffix}}"
state_container="${STATE_CONTAINER:-tfstate}"
infrastructure_identity="${INFRASTRUCTURE_IDENTITY:-cbl-cli-terraform}"
github_owner="${GITHUB_OWNER:-circuitbreakerlabs}"
github_repository="${GITHUB_REPOSITORY:-cli}"
repository="${github_owner}/${github_repository}"

[[ "$state_storage_account" =~ ^[a-z0-9]{3,24}$ ]] ||
  fail "STATE_STORAGE_ACCOUNT must contain 3-24 lowercase letters or digits"

progress "Using Azure subscription $subscription_id"
for provider_namespace in Microsoft.CodeSigning Microsoft.Storage; do
  progress "Registering $provider_namespace"
  az provider register \
    --subscription "$subscription_id" \
    --namespace "$provider_namespace" \
    --wait \
    --output none \
    --only-show-errors
done

progress "Reconciling resource groups"
az group create \
  --subscription "$subscription_id" \
  --name "$state_resource_group" \
  --location "$azure_location" \
  --tags managed-by=manual-bootstrap repository="$repository" \
  --output none \
  --only-show-errors
az group create \
  --subscription "$subscription_id" \
  --name "$signing_resource_group" \
  --location "$azure_location" \
  --tags managed-by=manual-bootstrap repository="$repository" \
  --output none \
  --only-show-errors

if az storage account show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --output none \
  --only-show-errors 2>/dev/null; then
  progress "Reconciling existing storage account $state_storage_account"
else
  progress "Creating storage account $state_storage_account"
  az storage account create \
    --subscription "$subscription_id" \
    --resource-group "$state_resource_group" \
    --name "$state_storage_account" \
    --location "$azure_location" \
    --kind StorageV2 \
    --sku Standard_LRS \
    --min-tls-version TLS1_2 \
    --allow-blob-public-access false \
    --allow-shared-key-access false \
    --public-network-access Enabled \
    --require-infrastructure-encryption true \
    --tags managed-by=manual-bootstrap repository="$repository" \
    --output none \
    --only-show-errors
fi

storage_kind="$(az storage account show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --query kind --output tsv --only-show-errors)"
storage_sku="$(az storage account show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --query sku.name --output tsv --only-show-errors)"
infrastructure_encryption="$(az storage account show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --query encryption.requireInfrastructureEncryption --output tsv --only-show-errors)"

[[ "$storage_kind" == "StorageV2" ]] ||
  fail "existing storage account must use kind StorageV2 (found $storage_kind)"
[[ "$storage_sku" == "Standard_LRS" ]] ||
  fail "existing storage account must use SKU Standard_LRS (found $storage_sku)"
[[ "$infrastructure_encryption" == "true" ]] ||
  fail "existing storage account must have infrastructure encryption enabled"

az storage account update \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --min-tls-version TLS1_2 \
  --allow-blob-public-access false \
  --allow-shared-key-access false \
  --public-network-access Enabled \
  --tags managed-by=manual-bootstrap repository="$repository" \
  --output none \
  --only-show-errors

progress "Enabling state recovery settings"
az storage account blob-service-properties update \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --account-name "$state_storage_account" \
  --enable-versioning true \
  --enable-delete-retention true \
  --delete-retention-days 7 \
  --enable-container-delete-retention true \
  --container-delete-retention-days 7 \
  --output none \
  --only-show-errors

container_exists="$(az storage container-rm exists \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --storage-account "$state_storage_account" \
  --name "$state_container" \
  --query exists --output tsv --only-show-errors)"
if [[ "$container_exists" != "true" ]]; then
  progress "Creating private state container $state_container"
  az storage container-rm create \
    --subscription "$subscription_id" \
    --resource-group "$state_resource_group" \
    --storage-account "$state_storage_account" \
    --name "$state_container" \
    --public-access off \
    --output none \
    --only-show-errors
else
  progress "State container $state_container already exists"
fi

if ! az identity show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$infrastructure_identity" \
  --output none \
  --only-show-errors 2>/dev/null; then
  progress "Creating infrastructure managed identity $infrastructure_identity"
  az identity create \
    --subscription "$subscription_id" \
    --resource-group "$state_resource_group" \
    --name "$infrastructure_identity" \
    --location "$azure_location" \
    --tags managed-by=manual-bootstrap repository="$repository" \
    --output none \
    --only-show-errors
else
  progress "Managed identity $infrastructure_identity already exists"
fi

identity_client_id="$(az identity show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$infrastructure_identity" \
  --query clientId --output tsv --only-show-errors)"
identity_principal_id="$(az identity show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$infrastructure_identity" \
  --query principalId --output tsv --only-show-errors)"

federated_credential_name="github-azure-infrastructure"
federated_subject="repo:${repository}:environment:azure-infrastructure"
if az identity federated-credential show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --identity-name "$infrastructure_identity" \
  --name "$federated_credential_name" \
  --output none \
  --only-show-errors 2>/dev/null; then
  progress "Reconciling GitHub OIDC credential"
  az identity federated-credential update \
    --subscription "$subscription_id" \
    --resource-group "$state_resource_group" \
    --identity-name "$infrastructure_identity" \
    --name "$federated_credential_name" \
    --issuer "$GITHUB_OIDC_ISSUER" \
    --subject "$federated_subject" \
    --audiences "$GITHUB_OIDC_AUDIENCE" \
    --output none \
    --only-show-errors
else
  progress "Creating GitHub OIDC credential"
  az identity federated-credential create \
    --subscription "$subscription_id" \
    --resource-group "$state_resource_group" \
    --identity-name "$infrastructure_identity" \
    --name "$federated_credential_name" \
    --issuer "$GITHUB_OIDC_ISSUER" \
    --subject "$federated_subject" \
    --audiences "$GITHUB_OIDC_AUDIENCE" \
    --output none \
    --only-show-errors
fi

storage_account_id="$(az storage account show \
  --subscription "$subscription_id" \
  --resource-group "$state_resource_group" \
  --name "$state_storage_account" \
  --query id --output tsv --only-show-errors)"
state_container_id="${storage_account_id}/blobServices/default/containers/${state_container}"
signing_resource_group_id="$(az group show \
  --subscription "$subscription_id" \
  --name "$signing_resource_group" \
  --query id --output tsv --only-show-errors)"

ensure_role_assignment "$identity_principal_id" "Reader" "$storage_account_id"
ensure_role_assignment "$identity_principal_id" "Storage Blob Data Contributor" "$state_container_id"
ensure_role_assignment "$identity_principal_id" "Contributor" "$signing_resource_group_id"
ensure_role_assignment "$identity_principal_id" "Role Based Access Control Administrator" "$signing_resource_group_id"

cat <<EOF

Azure bootstrap is ready.

Configure these variables on the GitHub environment 'azure-infrastructure':

AZURE_CLIENT_ID=$identity_client_id
AZURE_TENANT_ID=$tenant_id
AZURE_SUBSCRIPTION_ID=$subscription_id
TF_STATE_RESOURCE_GROUP=$state_resource_group
TF_STATE_STORAGE_ACCOUNT=$state_storage_account
TF_STATE_CONTAINER=$state_container
TERRAFORM_GITHUB_APP_ID=<dedicated GitHub App ID>

Then configure TERRAFORM_GITHUB_APP_PRIVATE_KEY as an environment secret.
EOF
