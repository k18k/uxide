//! The privacy manifest of an iOS app: `PrivacyInfo.xcprivacy`. The App Store
//! refuses an app that uses certain parts of the system without a reason in it:
//! https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::ios::plist_value;

/// `[ios.privacy]` in `uxide.toml`, and `ios-privacy` in a crate with native
/// code. Apple's names are long; here they can go without what they all start
/// with: `DiskSpace` for `NSPrivacyAccessedAPICategoryDiskSpace`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Privacy {
    /// Why the app uses a part of the system: `DiskSpace = ["E174.1"]`.
    #[serde(default)]
    pub reasons: BTreeMap<String, Vec<String>>,
    /// Whether the app tracks people across apps and sites of others.
    #[serde(default)]
    pub tracking: bool,
    /// The servers it does that with.
    #[serde(default)]
    pub tracking_domains: Vec<String>,
    /// What the app learns about people and sends away.
    #[serde(default)]
    pub collected: Vec<Collected>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collected {
    /// Such as `EmailAddress`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Such as `["AppFunctionality"]`.
    pub purposes: Vec<String>,
    /// Whether it is kept together with who the person is.
    #[serde(default)]
    pub linked: bool,
    #[serde(default)]
    pub tracking: bool,
}

/// What a file of a module uses, in `module.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reason {
    pub api: String,
    pub reason: String,
}

const CATEGORY: &str = "NSPrivacyAccessedAPICategory";
const COLLECTED: &str = "NSPrivacyCollectedDataType";
const PURPOSE: &str = "NSPrivacyCollectedDataTypePurpose";

/// What every app uses, by Uxide itself and by Rust's standard library.
const ALWAYS: [(&str, &str); 3] = [
    // `storage`, which only the app itself can read.
    ("UserDefaults", "CA92.1"),
    // `now` measures how much time has passed.
    ("SystemBootTime", "35F9.1"),
    // Reading a file asks for its size. The files are those of the app.
    ("FileTimestamp", "C617.1"),
];

/// Each part of the system that needs a reason, with the names that code which
/// uses it leaves in an app.
const NAMES: [(&str, &[&str]); 5] = [
    (
        "FileTimestamp",
        &[
            "_stat",
            "_fstat",
            "_lstat",
            "_fstatat",
            "_getattrlist",
            "_getattrlistbulk",
            "_fgetattrlist",
            "_getattrlistat",
            "fileModificationDate",
            "_NSFileCreationDate",
            "_NSFileModificationDate",
            "_NSURLContentModificationDateKey",
            "_NSURLCreationDateKey",
        ],
    ),
    ("SystemBootTime", &["systemUptime", "_mach_absolute_time"]),
    (
        "DiskSpace",
        &[
            "_statfs",
            "_statvfs",
            "_fstatfs",
            "_fstatvfs",
            "_NSFileSystemFreeSize",
            "_NSFileSystemSize",
            "_NSURLVolumeAvailableCapacityKey",
            "_NSURLVolumeAvailableCapacityForImportantUsageKey",
            "_NSURLVolumeAvailableCapacityForOpportunisticUsageKey",
            "_NSURLVolumeTotalCapacityKey",
        ],
    ),
    ("ActiveKeyboards", &["activeInputModes"]),
    ("UserDefaults", &["_OBJC_CLASS_$_NSUserDefaults"]),
];

fn full(start: &str, name: &str) -> String {
    if name.starts_with(start) { name.to_string() } else { format!("{start}{name}") }
}

impl Privacy {
    /// Adds what a crate with native code needs.
    pub fn add(&mut self, other: Privacy) {
        for (api, reasons) in other.reasons {
            self.reasons.entry(api).or_default().extend(reasons);
        }
        self.tracking |= other.tracking;
        self.tracking_domains.extend(other.tracking_domains);
        self.collected.extend(other.collected);
    }

    /// All the reasons of an app that has these modules.
    fn all(&self, modules: &[&Reason]) -> BTreeMap<String, BTreeSet<String>> {
        let mut all: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let own = self.reasons.iter().flat_map(|(api, reasons)| reasons.iter().map(move |reason| (&**api, &**reason)));
        let modules = modules.iter().map(|entry| (&*entry.api, &*entry.reason));
        for (api, reason) in ALWAYS.into_iter().chain(modules).chain(own) {
            all.entry(full(CATEGORY, api)).or_default().insert(reason.to_string());
        }
        all
    }

    /// The file for the app.
    pub fn manifest(&self, modules: &[&Reason]) -> String {
        let table = |entries: Vec<(&str, toml::Value)>| {
            toml::Value::Table(entries.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
        };
        let texts = |texts: Vec<String>| toml::Value::from(texts);
        let accessed: Vec<_> = self
            .all(modules)
            .into_iter()
            .map(|(api, reasons)| {
                table(vec![
                    ("NSPrivacyAccessedAPIType", api.into()),
                    ("NSPrivacyAccessedAPITypeReasons", texts(reasons.into_iter().collect())),
                ])
            })
            .collect();
        let collected = self.collected.iter().map(|data| {
            table(vec![
                ("NSPrivacyCollectedDataType", full(COLLECTED, &data.kind).into()),
                ("NSPrivacyCollectedDataTypeLinked", data.linked.into()),
                ("NSPrivacyCollectedDataTypeTracking", data.tracking.into()),
                (
                    "NSPrivacyCollectedDataTypePurposes",
                    texts(data.purposes.iter().map(|purpose| full(PURPOSE, purpose)).collect()),
                ),
            ])
        });
        let contents = table(vec![
            ("NSPrivacyAccessedAPITypes", accessed.into()),
            ("NSPrivacyCollectedDataTypes", collected.collect::<Vec<_>>().into()),
            ("NSPrivacyTracking", self.tracking.into()),
            ("NSPrivacyTrackingDomains", texts(self.tracking_domains.clone())),
        ]);
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n{}</plist>\n",
            plist_value(&contents, "")
        )
    }

    /// What a built app uses without a reason, and by what one sees it.
    pub fn missing(&self, modules: &[&Reason], app: &[u8]) -> Vec<(&'static str, &'static str)> {
        let given = self.all(modules);
        let named = |name: &str| {
            let name: Vec<u8> = name.bytes().chain([0]).collect();
            // A whole name, not the end of a longer one.
            app.windows(name.len())
                .enumerate()
                .any(|(at, part)| part == name && (at == 0 || !app[at - 1].is_ascii_graphic()))
        };
        NAMES
            .into_iter()
            .filter(|(api, _)| !given.contains_key(&full(CATEGORY, api)))
            .filter_map(|(api, names)| Some((api, names.iter().copied().find(|name| named(name))?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Privacy {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn every_app_says_why_it_uses_what_uxide_uses() {
        let manifest = Privacy::default().manifest(&[]);
        for text in [
            "<key>NSPrivacyTracking</key>\n\t<false/>",
            "<string>NSPrivacyAccessedAPICategoryUserDefaults</string>",
            "<string>CA92.1</string>",
            "<string>NSPrivacyAccessedAPICategorySystemBootTime</string>",
            "<string>35F9.1</string>",
        ] {
            assert!(manifest.contains(text), "{text} is not in {manifest}");
        }
    }

    #[test]
    fn the_reasons_of_modules_and_of_the_app_are_added_once() {
        let own = read(
            "reasons = { DiskSpace = [\"E174.1\"], NSPrivacyAccessedAPICategoryFileTimestamp = [\"C617.1\"] }\n\
             [[collected]]\ntype = \"EmailAddress\"\nlinked = true\npurposes = [\"AppFunctionality\"]",
        );
        let module = Reason { api: "FileTimestamp".into(), reason: "3B52.1".into() };
        let manifest = own.manifest(&[&module]);
        assert_eq!(manifest.matches("CategoryFileTimestamp").count(), 1);
        assert_eq!(manifest.matches("C617.1").count(), 1);
        assert!(manifest.contains("3B52.1") && manifest.contains("NSPrivacyAccessedAPICategoryDiskSpace"));
        assert!(manifest.contains("<string>NSPrivacyCollectedDataTypePurposeAppFunctionality</string>"));
    }

    #[test]
    fn what_the_code_uses_without_a_reason_is_found_by_its_name() {
        let app = b"\0_fstat\0_statfs\0NSFileSystemSize\0my_activeInputModes\0";
        assert_eq!(Privacy::default().missing(&[], app), [("DiskSpace", "_statfs")]);
        assert!(read("reasons = { DiskSpace = [\"E174.1\"] }").missing(&[], app).is_empty());
        assert_eq!(Privacy::default().missing(&[], b"activeInputModes\0"), [("ActiveKeyboards", "activeInputModes")]);
    }
}
