# Release guide

[Mac Remote](../README.md) ships as a universal app for Apple silicon and Intel. The two distribution channels share source code, but use different Apple identities and packaging.

| Channel | Workflow | Result |
| --- | --- | --- |
| GitHub | [Release](../.github/workflows/release.yml) | Developer ID signed, notarized app in `Mac-Remote.zip`, plus a SHA-256 checksum |
| Mac App Store | [Mac App Store](../.github/workflows/mac-app-store.yml) | Sandboxed app signed with Apple Distribution inside a Mac Installer Distribution package for Apple |

## Prepare a version

1. Update the workspace version in [Cargo.toml](../Cargo.toml) and the local package entries in [Cargo.lock](../Cargo.lock). Use `major.minor.patch`.
2. Check the [test suite](../CONTRIBUTING.md) and the CI run on `main`. Test pairing, playback, volume on a supported audio setup, and keyboard input on a real TV.
3. Review the [download page](https://mac-remote.app/#download), support information, and release notes. Keep release signing separate from pull request jobs.

## GitHub downloads

### Prepare a ZIP without publishing

Run [Release](https://github.com/ianmarmour/mac-remote/actions/workflows/release.yml) on `main` with the tag field **empty**. The workflow builds a universal app, signs it on a fresh runner, and submits it to [Apple’s notary service](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution). After Apple accepts it, the workflow attaches the ticket to the app and rebuilds the ZIP.

A separate runner extracts the final ZIP, checks both architectures, verifies the signature, checks the ticket and Gatekeeper assessment, and runs the UI smoke test. Download the artifact with **verified** in its name. Extract the outer Actions archive once to get the two release files.

| File | Purpose |
| --- | --- |
| `Mac-Remote.zip` | Distributable app with its notarization ticket |
| `Mac-Remote.zip.sha256` | Digest of that exact ZIP |

The regular CI artifact is an ad hoc build for testing. Intermediate artifacts in the Release workflow are also for the pipeline only. Attach only the two verified files to a release.

### Verify a download on macOS

Run these commands in a new directory containing both files. The ZIP keeps the app’s bundle structure and signature intact.

```sh
shasum -a 256 -c Mac-Remote.zip.sha256
ditto -x -k Mac-Remote.zip .
codesign --verify --strict --all-architectures --verbose "Mac Remote.app"
xcrun stapler validate "Mac Remote.app"
spctl --assess --type execute --verbose "Mac Remote.app"
```

### Publish

Choose one path per version.

- **Reviewed draft.** Create a draft in GitHub Releases for the exact commit used by the verified run. Attach the ZIP and checksum. Check the title, version, and notes before publishing the draft.
- **Automatic release.** Push an annotated `vX.Y.Z` tag at the tip of `main`. A tag job requests the Release workflow on `main`. The workflow checks the tag against the commit and Cargo version, rebuilds and verifies the app, then publishes the two files with the tag message as release notes. Check the follow-up workflow run for the result.

The tag and workflow must refer to the same commit. An `app-store-*` tag never starts a GitHub release.

## Mac App Store

Run [Mac App Store](https://github.com/ianmarmour/mac-remote/actions/workflows/mac-app-store.yml) on `main`. The build number is the workflow run number followed by the run attempt.

| Action | Effect |
| --- | --- |
| `package` | Save the signed package for private testing. Available only while the repository is private. |
| `validate` | Check the signed package with Apple without uploading a build. |
| `upload` | Validate and send the build to App Store Connect. |

For a new app, register the bundle identifier in [Info.plist](../packaging/Info.plist) and create the matching App Store Connect record before validation. After upload, select the processed build in App Store Connect, check the screenshots and privacy answers, and provide pairing instructions and a filmed hardware demonstration for [App Review](https://developer.apple.com/help/app-review/before-submitting-for-review/complete-review/). Review submission and storefront availability are separate from the upload.

## Signing configuration

Restrict each GitHub Actions environment to the **main branch**. Set `APPLE_TEAM_ID` as a variable in both environments. Store the following values as environment secrets, keeping local originals outside the checkout.

| Environment | Secret | Value |
| --- | --- | --- |
| `developer-id` | `SIGNING_CERTIFICATE` | Base64-encoded Developer ID Application identity with its private key, exported as a password-protected PKCS #12 file |
| `developer-id` | `SIGNING_CERTIFICATE_PASSWORD` | Password for that export |
| `mac-app-store` | `MAC_APP_CERTIFICATE` | Base64-encoded Apple Distribution PKCS #12 identity |
| `mac-app-store` | `MAC_INSTALLER_CERTIFICATE` | Base64-encoded Mac Installer Distribution PKCS #12 identity |
| `mac-app-store` | `MAC_CERTIFICATE_PASSWORD` | Password shared by the two store exports |
| `mac-app-store` | `MAC_APP_PROFILE` | Base64-encoded provisioning profile for the app, team, and distribution certificate |
| `mac-app-store` | `APP_STORE_KEY`, `APP_STORE_KEY_ID`, `APP_STORE_ISSUER_ID` | App Store Connect team API key in its original PEM format, key ID, and issuer ID |

Only the notarization step uses the App Store Connect key during a GitHub release. The Developer ID key stays on the signing runner for that job. Review changes to workflows and packaging scripts before merging them to `main`.

Before changing repository visibility, check the commit history, Actions logs, and unexpired artifacts. [Changing visibility](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility) can expose past runs. Signed app packages retained by earlier workflows remain available until they expire or are removed.
