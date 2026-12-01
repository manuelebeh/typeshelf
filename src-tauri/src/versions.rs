//! Comparing font versions: the `name` table says "Version 2.001;PS 2.0;hotconv 1.0", an
//! application may only say "2.001".

/// The number a version string is about, without trailing zeros: "Version 2.100" → "2.1".
pub fn key(version: &str) -> Option<String> {
    let start = version.find(|c: char| c.is_ascii_digit())?;
    let rest = &version[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    let number = rest[..end].trim_end_matches('.');
    Some(match number.contains('.') {
        true => number.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => number.to_string(),
    })
}

/// How well a copy answers a wanted version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Different,
    /// One of the two versions cannot be read, or none was asked.
    Unknown,
    Exact,
}

pub fn fit(wanted: Option<&str>, found: Option<&str>) -> Fit {
    match (wanted.and_then(key), found.and_then(key)) {
        (Some(a), Some(b)) if a == b => Fit::Exact,
        (Some(_), Some(_)) => Fit::Different,
        _ => Fit::Unknown,
    }
}

/// Whether `version` is none of those already kept: each can be told apart from it. A number
/// that cannot be read makes it a duplicate.
pub fn is_new<'a>(kept: impl IntoIterator<Item = Option<&'a str>>, version: Option<&str>) -> bool {
    kept.into_iter().all(|k| fit(k, version) == Fit::Different)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_number_of_a_version() {
        assert_eq!(key("Version 2.001;PS 2.0;hotconv 1.0").as_deref(), Some("2.001"));
        assert_eq!(key("2.100").as_deref(), Some("2.1"));
        assert_eq!(key("Version 3.000").as_deref(), Some("3"));
        assert_eq!(key("10").as_deref(), Some("10"));
        assert_eq!(key("v1.5.2 beta").as_deref(), Some("1.5.2"));
        assert_eq!(key("unknown"), None);
    }

    #[test]
    fn a_version_is_new_when_it_differs_from_all_those_kept() {
        assert!(is_new([], None));
        assert!(is_new([Some("1.0"), Some("2.0")], Some("3.0")));
        assert!(!is_new([Some("1.0"), Some("2.0")], Some("Version 2.000")));
        assert!(!is_new([Some("1.0")], None));
        assert!(!is_new([None], Some("2.0")));
    }

    #[test]
    fn only_two_readable_versions_can_differ() {
        assert_eq!(fit(Some("Version 1.10"), Some("1.1")), Fit::Exact);
        assert_eq!(fit(Some("2.0"), Some("1.0")), Fit::Different);
        assert_eq!(fit(None, Some("1.0")), Fit::Unknown);
        assert_eq!(fit(Some("2.0"), None), Fit::Unknown);
    }
}
