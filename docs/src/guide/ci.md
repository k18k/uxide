# Building in GitHub Actions

This page sets up GitHub Actions to test, build, sign and upload your app, so that nobody on the team needs a Mac. Since 0.1.2.

```bash
uxide ci github              # in a project that exists
uxide new my-app --ci github # with a new app
```

This writes `.github/workflows/app.yml`. It is yours from then on.

- **Every push** is formatted, linted and tested, compiled for all platforms with `uxide check`, and tested in a browser.
- **A tag** such as `v1.2.0` builds for both stores, signs, and uploads to TestFlight and to the internal track of Google Play. Raise `version` and `build` in `uxide.toml` first. `v1.2.0-staging` does it for the [variant](variants.md) `staging`. Since 0.2: variants.
- **By hand**, with *Run workflow* on GitHub, it ships a branch, in the variant you name.

It uses the keys of an environment called `stores` (Settings → Environments). Let that environment wait for an approval, and only people you name can ship.

The tests and a signed bundle for Android have run on GitHub. A signed build for iOS and both uploads have not been tried yet ([#156](https://github.com/k18k/uxide/issues/156)).

## Keys for Google Play

1. Make a key for uploads, if you have none. Keep the file and its password in a safe place, and out of the repository:

   ```bash
   keytool -genkeypair -keystore release.jks -alias upload -keyalg RSA -keysize 4096 -validity 10000
   ```

   ```toml
   [android.signing]
   keystore = "release.jks"
   alias = "upload"
   ```

2. Create the app in the Play Console, and upload the first bundle there by hand. Google's interface for programs cannot create an app.
3. In Google Cloud, create a service account with a key in JSON, and turn on the Google Play Android Developer API. Invite the account's address in the Play Console, with the right to release the app to testing tracks.

| Secret | |
|---|---|
| `ANDROID_KEYSTORE` | The file as text: `base64 -i release.jks` |
| `ANDROID_KEYSTORE_PASSWORD` | Its password |
| `GOOGLE_ACCOUNT` | The content of the JSON file |

## Keys for the App Store

1. Join the Apple Developer Program, and set `team` under `[ios]` in `uxide.toml`. An open source app, whose builders have different teams, leaves it out and sets the variable `UXIDE_TEAM` in the workflow.
2. Register the `id` of the app and create the app in App Store Connect.
3. There, under Users and Access → Integrations, create a key for the App Store Connect API with the role Admin. With it Xcode makes the certificates it needs itself.

| Secret | |
|---|---|
| `APPLE_KEY` | The content of the `.p8` file, which can be downloaded once |
| `APPLE_KEY_ID` | The id of the key |
| `APPLE_ISSUER` | The issuer id above the list of keys |

## Names for crash reports

The workflow keeps the folder `symbols` of each release for 90 days. Put it back into `target/uxide/<package>/`, or `target/uxide/<package>-<variant>/`, to use [`uxide symbolicate`](after-release.md#crash-reports).
