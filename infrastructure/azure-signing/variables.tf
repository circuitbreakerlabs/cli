variable "location" {
  description = "Azure region for the Artifact Signing resources."
  type        = string
  default     = "East US"
}

variable "name_prefix" {
  description = "Prefix used for human-readable Azure resource names."
  type        = string
  default     = "cbl-cli"
}

variable "signing_resource_group_name" {
  description = "Resource group created by the Azure bootstrap script."
  type        = string
  default     = "cbl-cli-signing"
}

variable "github_owner" {
  description = "GitHub organization that owns the release repository."
  type        = string
  default     = "circuitbreakerlabs"
}

variable "github_repository" {
  description = "GitHub repository whose release environment is managed."
  type        = string
  default     = "cli"
}

variable "identity_validation_id" {
  description = "Approved Artifact Signing identity validation UUID. Leave empty for the first-stage deployment."
  type        = string
  default     = ""

  validation {
    condition     = trimspace(var.identity_validation_id) == "" || can(regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$", trimspace(var.identity_validation_id)))
    error_message = "identity_validation_id must be empty or a UUID from the Artifact Signing identity validation page."
  }
}
