# Azure release-signing infrastructure

This directory provisions the Azure and GitHub resources needed for `cargo-dist`
artifact signing. It has two parts:

- [`bootstrap-azure.sh`](bootstrap-azure.sh) performs the one-time Azure setup
  needed for remote state and GitHub OIDC deployments. These trust-boundary
  resources are deliberately kept outside OpenTofu state.
- [`azure-signing/`](azure-signing/) is the managed OpenTofu root. CI applies it
  from `main` to create the Artifact Signing resources and GitHub `release`
  environment.

## Prerequisites

The bootstrap operator needs Azure CLI access with permission to create resource
groups, register resource providers, create managed identities and federated
credentials, and grant roles.

Create a dedicated GitHub App and install it only on
`circuitbreakerlabs/cli`. Give it these repository permissions:

- Metadata: read (implicit)
- Administration: read and write
- Environments: read and write

Generate a private key for the App. The private key must never be passed to the
bootstrap script or OpenTofu because it would risk being written to logs or
state.

## Bootstrap Azure

Authenticate to Azure, select the intended subscription, and run:

```sh
az login
./infrastructure/bootstrap-azure.sh
```

The script is idempotent and can be rerun to reconcile the setup. It creates:

- `cbl-cli-terraform`, containing remote-state storage and the deployment
  managed identity;
- `cbl-cli-signing`, containing all managed Artifact Signing resources;
- a GitHub OIDC credential scoped to the `azure-infrastructure` environment;
- least-privilege state access and deployment roles; and
- registration for the `Microsoft.CodeSigning` and `Microsoft.Storage`
  resource providers.

The defaults can be overridden with these environment variables:

| Variable                  | Default                                              |
| ------------------------- | ---------------------------------------------------- |
| `AZURE_SUBSCRIPTION_ID`   | Current Azure CLI subscription                       |
| `AZURE_LOCATION`          | `eastus`                                             |
| `STATE_RESOURCE_GROUP`    | `cbl-cli-terraform`                                  |
| `SIGNING_RESOURCE_GROUP`  | `cbl-cli-signing`                                    |
| `STATE_STORAGE_ACCOUNT`   | `cblclitf` plus an eight-character subscription hash |
| `STATE_CONTAINER`         | `tfstate`                                            |
| `INFRASTRUCTURE_IDENTITY` | `cbl-cli-terraform`                                  |
| `GITHUB_OWNER`            | `circuitbreakerlabs`                                 |
| `GITHUB_REPOSITORY`       | `cli`                                                |

Azure Storage account names are globally unique. If the generated name is
unavailable, choose a lowercase alphanumeric name of 3-24 characters and rerun:

```sh
STATE_STORAGE_ACCOUNT=cblclitfexample ./infrastructure/bootstrap-azure.sh
```

Do not change these values after the first successful deployment without also
updating the GitHub environment and migrating the OpenTofu state.

## Configure GitHub

In repository settings, create an environment named `azure-infrastructure`.
Set its deployment branch policy to selected branches and tags, then allow only
the `main` branch. No required reviewer is needed.

The script prints the exact values for these environment variables:

- `AZURE_CLIENT_ID`
- `AZURE_TENANT_ID`
- `AZURE_SUBSCRIPTION_ID`
- `TF_STATE_RESOURCE_GROUP`
- `TF_STATE_STORAGE_ACCOUNT`
- `TF_STATE_CONTAINER`

Also set `TERRAFORM_GITHUB_APP_ID` to the dedicated GitHub App's numeric App ID,
and add its private key as the environment secret
`TERRAFORM_GITHUB_APP_PRIVATE_KEY`.

The Azure client, tenant, and subscription identifiers are configuration rather
than credentials. Authentication uses short-lived GitHub OIDC tokens.

## Deploy signing resources

Merge the infrastructure change to `main`. The **Deploy Azure signing
infrastructure** workflow will create the Artifact Signing account, release
identity, and GitHub `release` environment. It initially omits certificate
profiles.

After Microsoft approves the public-trust identity validation, add its UUID as
the `AZURE_SIGNING_IDENTITY_VALIDATION_ID` variable on the
`azure-infrastructure` environment and manually run the workflow. That apply
creates both `PublicTrustTest` and `PublicTrust` profiles.

The release workflow consumes the production profile through
`dist-workspace.toml`. The `cargo_dist_test_configuration` and
`cargo_dist_production_configuration` OpenTofu outputs expose the corresponding
values using cargo-dist's configuration field names.

The bootstrap resources are intentionally not tracked by OpenTofu. Changes to
the deployment identity, OIDC trust, state storage, or bootstrap role grants
must be reviewed and performed manually through this runbook.

## Tooling

CI uses OpenTofu 1.10.7. The managed root's provider dependency lock file is
committed so validation and deployment resolve the same provider releases.
