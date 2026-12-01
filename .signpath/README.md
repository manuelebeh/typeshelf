# Windows code signing with SignPath

The release workflow signs the Windows build through [SignPath](https://signpath.io) when its secrets exist (see the header of `.github/workflows/release.yml`). Without them the build is simply not signed.

Two artifact configurations have to exist in the SignPath project. Copy them from this folder:

| Slug | File | What it signs |
|---|---|---|
| `exe` | [exe.xml](exe.xml) | `typeshelf.exe`, before it goes into the installers |
| `installers` | [installers.xml](installers.xml) | the `.msi` and the `-setup.exe` |

Set up once:

1. Apply to the SignPath Foundation for open-source projects, with the repository and its [code signing policy](../README.md#code-signing-policy).
2. In the SignPath project, add GitHub as a trusted build system and create the signing policy (for example `release-signing`) with the origin check on this repository.
3. Create an API token for a submitter, and add it to the `release` environment as the secret `SIGNPATH_API_TOKEN`, with the variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_POLICY_SLUG`.
