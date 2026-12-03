//! Settings imposed by an organisation, which the person cannot change in Typeshelf.
//!
//! - macOS: preferences of `dev.typeshelf.app` that a configuration profile (MDM) forces.
//! - Windows: the registry values of `Software\Policies\Typeshelf`, machine first, then user.
//! - Linux: `/etc/typeshelf/policy.json`, an object of the keys below.
//!
//! The keys are the names of the settings in the window (`google`, `fontFormat`…). A value that
//! is not valid for its key is ignored, as is any other key.

use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Bool,
    /// One of these values.
    Choice(&'static [&'static str]),
}

const KEYS: &[(&str, Kind)] = &[
    ("updateCheck", Kind::Bool),
    ("google", Kind::Bool),
    ("googleCjk", Kind::Bool),
    ("plugins", Kind::Bool),
    ("pluginsGoogle", Kind::Bool),
    ("pluginsFamily", Kind::Bool),
    ("pluginsAsk", Kind::Bool),
    ("pluginInstall", Kind::Bool),
    ("copyOnImport", Kind::Bool),
    ("folderCollections", Kind::Bool),
    ("blockWebFonts", Kind::Bool),
    ("trayKeep", Kind::Bool),
    ("fontFormat", Kind::Choice(&["any", "otf", "ttf"])),
    (
        "language",
        Kind::Choice(&[
            "auto", "en", "fr", "de", "es-ES", "es-419", "it", "nl", "pl", "pt-BR", "tr", "ru", "uk", "ja", "ko", "zh-Hans", "zh-Hant",
        ]),
    ),
];

/// The value in the form the window stores it ("true", "false", or the choice), when valid for the key.
fn normalize(key: &str, raw: &str) -> Option<String> {
    let (_, kind) = KEYS.iter().find(|(k, _)| *k == key)?;
    let raw = raw.trim();
    match kind {
        Kind::Bool => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some("true".into()),
            "false" | "0" | "no" => Some("false".into()),
            _ => None,
        },
        Kind::Choice(choices) => choices.contains(&raw).then(|| raw.to_string()),
    }
}

/// The keys of a JSON object, as `normalize` sees them.
#[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
fn from_json(text: &str) -> BTreeMap<String, String> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(key, value)| {
            let raw = match value {
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::String(s) => s,
                serde_json::Value::Number(n) => n.to_string(),
                _ => return None,
            };
            normalize(&key, &raw).map(|v| (key, v))
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn read() -> BTreeMap<String, String> {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_foundation_sys::preferences::{CFPreferencesAppValueIsForced, CFPreferencesCopyAppValue};
    let app = CFString::new("dev.typeshelf.app");
    KEYS.iter()
        .filter_map(|(key, _)| {
            let name = CFString::new(key);
            // SAFETY: both strings live through the calls; the value is owned by the wrapper.
            let value = unsafe {
                // Only what a profile forces: the person's own preferences are not a policy.
                if CFPreferencesAppValueIsForced(name.as_concrete_TypeRef(), app.as_concrete_TypeRef()) == 0 {
                    return None;
                }
                let raw = CFPreferencesCopyAppValue(name.as_concrete_TypeRef(), app.as_concrete_TypeRef());
                if raw.is_null() {
                    return None;
                }
                CFType::wrap_under_create_rule(raw)
            };
            let text = if let Some(b) = value.downcast::<CFBoolean>() {
                bool::from(b).to_string()
            } else if let Some(n) = value.downcast::<CFNumber>() {
                n.to_i64()?.to_string()
            } else {
                value.downcast::<CFString>()?.to_string()
            };
            normalize(key, &text).map(|v| ((*key).to_string(), v))
        })
        .collect()
}

#[cfg(windows)]
fn read() -> BTreeMap<String, String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn value(root: HKEY, name: &str) -> Option<String> {
        let path = wide("Software\\Policies\\Typeshelf");
        let name = wide(name);
        let mut buffer = [0u16; 128];
        let mut size = std::mem::size_of_val(&buffer) as u32;
        let mut kind = 0u32;
        // SAFETY: the strings end with a zero, the buffer is as long as announced.
        let status = unsafe {
            RegGetValueW(
                root,
                path.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ | RRF_RT_REG_DWORD,
                &mut kind,
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        if kind == REG_DWORD {
            let number = u32::from(buffer[0]) | (u32::from(buffer[1]) << 16);
            return Some(number.to_string());
        }
        let len = (size as usize / 2).min(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..len]).trim_end_matches('\0').to_string())
    }

    KEYS.iter()
        .filter_map(|(key, _)| {
            // The machine's policy wins over the user's.
            [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
                .into_iter()
                .find_map(|root| value(root, key).and_then(|v| normalize(key, &v)))
                .map(|v| ((*key).to_string(), v))
        })
        .collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn read() -> BTreeMap<String, String> {
    std::fs::read_to_string("/etc/typeshelf/policy.json").map(|t| from_json(&t)).unwrap_or_default()
}

/// The imposed settings, read once when Typeshelf starts.
pub fn all() -> &'static BTreeMap<String, String> {
    static POLICY: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    POLICY.get_or_init(read)
}

/// The imposed value of a yes/no setting, if there is one.
pub fn flag(key: &str) -> Option<bool> {
    all().get(key).map(|v| v == "true")
}

/// `wanted`, unless the organisation imposes the setting.
pub fn flag_or(key: &str, wanted: bool) -> bool {
    flag(key).unwrap_or(wanted)
}

#[tauri::command]
pub fn managed_settings() -> BTreeMap<String, String> {
    all().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yes_and_no_are_understood_in_every_spelling() {
        for yes in ["true", "TRUE", "1", " yes "] {
            assert_eq!(normalize("google", yes).as_deref(), Some("true"));
        }
        for no in ["false", "0", "No"] {
            assert_eq!(normalize("google", no).as_deref(), Some("false"));
        }
        assert_eq!(normalize("google", "maybe"), None);
    }

    #[test]
    fn every_language_of_the_interface_can_be_imposed() {
        for code in ["de", "es-419", "pt-BR", "zh-Hans", "zh-Hant", "ja", "auto"] {
            assert_eq!(normalize("language", code).as_deref(), Some(code));
        }
        assert_eq!(normalize("language", "xx"), None);
    }

    #[test]
    fn choices_and_unknown_keys_are_checked() {
        assert_eq!(normalize("fontFormat", "otf").as_deref(), Some("otf"));
        assert_eq!(normalize("fontFormat", "woff"), None);
        assert_eq!(normalize("language", "fr").as_deref(), Some("fr"));
        assert_eq!(normalize("theme", "dark"), None);
    }

    #[test]
    fn a_json_policy_keeps_only_valid_keys() {
        let policy = from_json(
            r#"{"google": false, "fontFormat": "ttf", "language": "xx", "theme": "light", "updateCheck": "0", "pluginsAsk": [1]}"#,
        );
        assert_eq!(policy.get("google").map(String::as_str), Some("false"));
        assert_eq!(policy.get("fontFormat").map(String::as_str), Some("ttf"));
        assert_eq!(policy.get("updateCheck").map(String::as_str), Some("false"));
        assert_eq!(policy.len(), 3);
        assert!(from_json("not json").is_empty());
    }
}
