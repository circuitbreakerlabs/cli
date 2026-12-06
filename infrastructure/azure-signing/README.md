# Azure Artifact Signing

This root is applied by `.github/workflows/deploy-azure-signing.yml` using the
managed identity created by `infrastructure/bootstrap-azure.sh`. It creates:

- a Basic Azure Artifact Signing account;
- a release-specific user-assigned managed identity and GitHub OIDC trust;
- the tag-restricted GitHub `release` environment;
- the three Azure environment secrets expected by cargo-dist; and
- after identity validation, `PublicTrustTest` and `PublicTrust` certificate
  profiles with signer role assignments.

## First deployment

Leave the `AZURE_SIGNING_IDENTITY_VALIDATION_ID` variable unset in the
`azure-infrastructure` GitHub environment. Merge the infrastructure change to
`main`; the workflow creates the account, release identity, and environment but
does not attempt to create certificate profiles.

In the Azure portal, open the Artifact Signing account and complete the public
trust identity-validation process. This is an external Microsoft approval and
cannot be completed by OpenTofu.

## Create profiles after approval

Copy the approved identity validation UUID from the Azure portal into an
`azure-infrastructure` environment variable named
`AZURE_SIGNING_IDENTITY_VALIDATION_ID`. Then manually dispatch **Deploy Azure
signing infrastructure**. The next plan creates both profiles and grants the
release identity `Artifact Signing Certificate Profile Signer` on each.

Inspect the workflow's apply output or run `tofu output` to obtain the
`cargo_dist_test_configuration` and `cargo_dist_production_configuration`
values accepted by cargo-dist's `azure-windows-sign` configuration. Releases
use the production configuration from `dist-workspace.toml`; the test output is
available for troubleshooting with the `PublicTrustTest` profile.

## Safety boundary

The release environment only permits tags matching `v*`. Its Azure credentials
are managed as GitHub environment secrets, and authentication uses short-lived
GitHub OIDC tokens; no Azure client secret is created.
