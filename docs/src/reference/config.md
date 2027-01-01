# uxide.toml

This page lists every key of `uxide.toml`, the file with the name, the id, the icon and the settings of an app. It sits next to `Cargo.toml`. Only `[app]` with `name` and `id` is required. A misspelled key is an error, not silently ignored.

```toml
[app]
name = "My App"                # under the icon and in the title bar
id = "com.example.myapp"       # bundle id and application id
version = "1.0.0"
build = 1                      # grows with every upload to a store
icon = "assets/icon.png"       # one square image; every size is made from it
platforms = ["ios", "android", "web"]
scheme = "myapp"               # links like myapp://orders/7
domains = ["example.com"]      # links like https://example.com/orders/7
languages = ["en", "pl"]       # of its texts, the usual one first
assets = "assets"              # a folder whose files ship with the app
orientation = "portrait"       # how a phone may be held

[[font]]                       # one block for each file
family = "Inter"
weight = 400
file = "assets/fonts/Inter-Regular.ttf"

[splash]                       # until the first screen is there
image = "assets/splash.png"
background = "#ffffff"
dark_background = "#111111"

[ios]
deployment_target = "18.0"
team = "ABCDE12345"
[ios.info]
NSCameraUsageDescription = "Scan receipts"
[ios.info.pl]                  # the same in another language
NSCameraUsageDescription = "Skanowanie paragonów"
[ios.build_settings]
SWIFT_STRICT_CONCURRENCY = "minimal"

[android]
min_sdk = 26
permissions = ["android.permission.CAMERA"]
dependencies = ["androidx.camera:camera-core:1.4.0"]
internet = true
google_services = "google-services.json" # for messages from a server
manifest = '<meta-data android:name="com.example.key" android:value="…" />'

[web]
title = "My App"
theme_color = "#ffffff"
lang = "en"
base = "/"
max_width = 640
push_key = "BEl62iUYg…"        # for messages from a server
head = '<meta name="description" content="…">'
```

## [app]

| Key | Default | |
|---|---|---|
| `name` | required | The name people see |
| `id` | required | At least two parts of letters, digits and underscores, each starting with a letter. It cannot change after publishing. |
| `version` | `"1.0.0"` | The version people see |
| `build` | `1` | A number that must grow with every upload |
| `icon` | a plain gray icon | One square image, at least 1024 pixels. The iOS icon, every Android size and the web icons are made from it. |
| `platforms` | `["ios", "android", "web"]` | What the app is for; there are `"gtk"`, `"windows"` and `"mac"` too, for [apps in a window](../guide/window.md). [Native modules](../guide/modules.md) need a fallback only for these, and `uxide check` compiles for each. |
| `scheme` | none | A link scheme of your own; see [links on phones](../guide/navigation.md#links-on-phones) |
| `domains` | none | Domains whose links open in the app |
| `languages` | those of the user | The languages the app has texts in, such as `pl`. [`language()`](../guide/device.md) picks one of them for the user, and calendars and other screens of the system follow it on iOS. |
| `assets` | none | A folder whose files [ship with the app](../guide/web-view.md#files-that-ship-with-the-app) |
| `orientation` | `"any"` | `"portrait"` or `"landscape"` for phones. Tablets turn freely. |

Since 0.1.1: `orientation`. Since 0.1.2: `languages`, `assets`.

## [[font]]

| Key | Default | |
|---|---|---|
| `family` | required | The name the font file itself states, used in `Theme::font` |
| `file` | required | A `.ttf` or `.otf` file, relative to `uxide.toml` |
| `weight` | `400` | 400 regular, 500 medium, 600 semibold, 700 bold |

## [splash]

What is seen [until the first screen is there](../guide/splash.md), on every platform. Since 0.2.

| Key | Default | |
|---|---|---|
| `image`, `dark_image` | the icon | A picture, relative to `uxide.toml` |
| `background` | `web.theme_color`, or white | A color like `#1a73e8` |
| `dark_background` | `background` if you set it, else black | The same in dark mode |
| `size` | `128` | The longer side of the picture in points, up to 192 |

## [ios]

| Key | Default | |
|---|---|---|
| `id` | that of `[app]` | Another bundle id, for an app that is in the App Store already |
| `deployment_target` | `"18.0"` | The oldest iOS version the app runs on |
| `team` | | Your Apple developer team id, needed for a device or a store |
| `devices` | `["iphone", "ipad"]` | What the app is made for. For an app with `["iphone"]` alone the App Store wants no pictures of an iPad; there it runs in a window like that of a phone. |
| `[ios.info]` | | Extra `Info.plist` entries, such as permission texts, also [in other languages](../guide/permissions.md#in-other-languages) |
| `[ios.build_settings]` | | Extra Xcode build settings. They win over those of Uxide; `OTHER_LDFLAGS` and `HEADER_SEARCH_PATHS` are added to them. |
| `[ios.entitlements]` | | What the app may use of the system, such as Apple Pay. `domains` adds its own. |
| `frameworks` | none | Frameworks of the system to link, like `["CallKit"]` |
| `[ios.privacy]` | | [What Apple wants to know](../guide/ship.md#what-apple-wants-to-know): `reasons` by the part of the system, `[[ios.privacy.collected]]`, and `tracking` with `tracking_domains`. Uxide adds its own reasons. |

Since 0.1.2: `id`, `[ios.entitlements]`, `frameworks`. Since 0.2: `[ios.privacy]`. Since 0.9: `devices`, and settings that win over those of Uxide.

### [[ios.package]]

A Swift package. Xcode does not have to be opened for it. Since 0.1.2.

```toml
[[ios.package]]
url = "https://github.com/apple/swift-collections"
version = "1.1.0"
products = ["Collections"]
```

| Key | |
|---|---|
| `url` | The repository, with one of `version`, `exact`, `branch` or `revision` |
| `version` | This version or a later compatible one |
| `exact`, `branch`, `revision` | Exactly this version, a branch, or a commit |
| `path` | A package in your project, instead of `url` |
| `products` | The libraries of it to link |

The versions a build has used are in `Package.resolved` next to your `Cargo.lock`. Commit it for the same reason.

### [[ios.xcframework]]

A compiled framework in your project. Since 0.1.2.

| Key | Default | |
|---|---|---|
| `path` | required | A compiled framework, relative to `uxide.toml` |
| `embed` | `true` | `false` for a static one, which becomes a part of the app itself |

## [android]

| Key | Default | |
|---|---|---|
| `id` | that of `[app]` | Another application id, for an app that is in Google Play already |
| `min_sdk` | `26` | The oldest Android version, as an API level |
| `permissions` | none | Permissions for the manifest |
| `dependencies` | none | Extra Gradle dependencies: names, or a `.jar` or `.aar` in your app |
| `internet` | `true` | `false` leaves out the permission for the network, so an app that works offline can prove it |
| `[android.signing]` | | `keystore`, a file, and `alias`: the key for [releases](../guide/ship.md#android). The passwords come from the environment. |
| `google_services` | none | The `google-services.json` of your Firebase project, for [messages from a server](../guide/push.md#android) |
| `manifest` | none | XML for `<application>` in the manifest, such as a `<provider>` or a `<service>` |

Since 0.1.1: `internet`, `manifest`. Since 0.1.2: `id`, `[android.signing]`. Since 0.3: `google_services`.

## [web]

| Key | Default | |
|---|---|---|
| `title` | the app's name | The title of the page |
| `theme_color` | `"#ffffff"` | The color of the browser's toolbar |
| `lang` | the first of `languages`, or `en` | The page's language |
| `base` | `"/"` | The folder the site is served from, such as `"/app/"` |
| `max_width` | no limit | The widest the app gets, in pixels; it is centered in a wider window |
| `push_key` | none | The public key (VAPID) of the server that sends [messages](../guide/push.md#web) |
| `head` | | Extra HTML for `<head>` |
| `splash` | | A file with HTML to show [while the app loads](../guide/splash.md#on-the-web), instead of the picture from `[splash]` |

Since 0.2: `splash`. Since 0.3: `push_key`.

## [values]

Texts, numbers and `true` or `false` that [`app_value!("name")`](../guide/variants.md#values-for-the-code) builds into the app. No secrets: everybody who has the app can read them. Since 0.2.

## [variant.…]

[Another build of the app](../guide/variants.md), such as `[variant.staging]`, for `--variant staging`. It has the keys of `[app]` and `values`, and the other sections below it, like `[variant.staging.ios]`. What it does not name stays as it is. Since 0.2.

## [mac]

What an app for the Mac has of its own; see [macOS](../guide/mac.md). Everything else comes from `[ios]`: `team`, `frameworks`, packages and the texts of `[ios.info]`. Since 0.5.

| Key | Default | |
|---|---|---|
| `id` | that of `[ios]` | Another bundle id. With the same one the App Store sells both apps as one |
| `category` | none | Where the store sorts it in, like `"public.app-category.productivity"`: [Apple's names](https://developer.apple.com/documentation/bundleresources/information-property-list/lsapplicationcategorytype). The App Store wants one |
| `[mac.info]` | | `Info.plist` entries beside those of `[ios.info]`, or in their place |
| `[mac.entitlements]` | | What the app may do besides, such as `"com.apple.security.print" = true`. Those of `[ios.entitlements]` are not taken over |
| `width` | `1000` | How large the window is at the first start, in points; afterwards as the user left it |
| `height` | `720` | The same for its height |
| `min_width` | `360` | How small people can make the window, in points |
| `min_height` | `300` | The same for its height |

## [gtk]

What the menu and shops for apps show; see [Linux](../guide/gtk.md). Since 0.5.

| Key | Default | |
|---|---|---|
| `architectures` | that of the computer | What `uxide build gtk` builds for: `["x86_64", "aarch64", "armv7"]` |
| `categories` | `["Utility"]` | Where the app is in the menu: [names of freedesktop.org](https://specifications.freedesktop.org/menu-spec/latest/category-registry.html) such as `Development` |
| `summary` | the name | One line about the app |
| `description` | the summary | A paragraph about it |
| `license` | none | Like `"MIT"` or `"LicenseRef-proprietary"` |
| `developer`, `homepage` | none | Who makes it, and an address |
| `gnome` | `"50"` | The version of the GNOME runtime that a Flatpak uses |
| `flatpak_permissions` | none | What a Flatpak may do besides, like `["--filesystem=xdg-music:ro"]` |
| `width` | `1000` | How large the window is at the first start, in points; afterwards as the user left it |
| `height` | `720` | The same for its height |
| `min_width` | `360` | How small people can make the window, in points |
| `min_height` | `300` | The same for its height |

## [windows]

What an app for Windows has of its own; see [Windows](../guide/windows.md). Since 0.8.

| Key | Default | |
|---|---|---|
| `developer` | the name | Who makes the app, for the details that Windows shows of the program |
| `width` | `1000` | How large the window is at the first start, in points; afterwards as the user left it |
| `height` | `720` | The same for its height |
| `min_width` | `360` | How small people can make the window, in points |
| `min_height` | `300` | The same for its height |

## [patchable]

Where an app with [patches](../guide/patches.md) looks for them. Since 0.4.1.

```toml
[patchable]
url = "https://example.com/patches"
keys = ["MFkwEwYH…", "MFkwEwYH…"]
```

| Key | Default | |
|---|---|---|
| `url` | required | The folder on your server with the files that `uxide patch` writes. `http://` works on phones only while developing |
| `keys` | required | The public keys that `uxide patch keys` prints. The app takes a patch that one of them has signed |

## [run]

For `uxide run` only. Nothing of it is in the app you ship. Since 0.1.2.

```toml
[run.env]
API_URL = "http://localhost:8008"
```

| Key | Default | |
|---|---|---|
| `server` | the program of the app's package, if its `uxide` has the feature `server` | The [server](../guide/server.md#run-both) that starts with the app: the name of a package in the workspace, or `false` for none. Since 0.6 |
| `env` | | What `uxide::env("API_URL")` returns; see [values for development](commands.md#values-for-development) |

## uxide.local.toml

What belongs to one person or one computer, and not into the repository: a file with this name beside `uxide.toml`, with the same keys. Since 0.11.

```toml
[ios]
team = "ABCDE12345"

[android]
google_services = "/Users/ada/keys/google-services.json"

[values]
server = "http://192.168.0.10:8080"
```

- It counts as if its lines stood in `uxide.toml`. So a value of a [variant](../guide/variants.md) still comes before one of `[values]`, and `[variant.…]` may stand here too. A list takes the place of the other list.
- `uxide new` puts it into `.gitignore`. In an older project add it yourself; a warning says so until then.
- It counts for a release too. `uxide build` and `uxide submit` say which values it changes.
- `uxide.toml` has to be right without it, since nobody else has it.

For the team alone there is the variable `UXIDE_TEAM`, for a server that builds the app. It comes before both files.
