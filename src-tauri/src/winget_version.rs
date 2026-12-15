//! Orders package versions the way winget does (`Version` in winget-cli's Versions.cpp).

use std::cmp::Ordering;

/// What is between two dots: a number, then text such as `-beta`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Part {
    number: u64,
    text: String,
}

impl Part {
    fn parse(part: &str) -> Self {
        let part = part.trim();
        let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, text) = match part[..digits].parse() {
            Ok(number) => (number, &part[digits..]),
            // No number, or one that is too large.
            Err(_) => (0, part),
        };
        Self { number, text: text.to_lowercase() }
    }

    fn is_empty(&self) -> bool {
        self.number == 0 && self.text.is_empty()
    }

    fn compare(&self, other: &Self) -> Ordering {
        self.number
            .cmp(&other.number)
            // 1.0-beta comes before 1.0.
            .then_with(|| self.text.is_empty().cmp(&other.text.is_empty()))
            .then_with(|| self.text.cmp(&other.text))
    }
}

/// Without what comes before the first number, as in `v1.2`, and without the zeros at the end.
fn parse(version: &str) -> Vec<Part> {
    let version = version.trim();
    let digit = version.find(|c: char| c.is_ascii_digit());
    let dot = version.find('.').unwrap_or(version.len());
    let start = digit.filter(|at| *at < dot).unwrap_or(0);

    let mut parts: Vec<Part> = version[start..].split('.').map(Part::parse).collect();
    while parts.last().is_some_and(Part::is_empty) {
        parts.pop();
    }
    parts
}

/// winget puts the version `Latest` above all others, and `Unknown` below.
fn rank(parts: &[Part]) -> i8 {
    match parts {
        [Part { number: 0, text }] if text == "latest" => 1,
        [Part { number: 0, text }] if text == "unknown" => -1,
        _ => 0,
    }
}

pub fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (parse(a), parse(b));
    let missing = Part::default();
    rank(&a).cmp(&rank(&b)).then_with(|| {
        (0..a.len().max(b.len()))
            .map(|i| a.get(i).unwrap_or(&missing).compare(b.get(i).unwrap_or(&missing)))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    })
}

/// The numbers written in `text`, each split at its dots: `App 1.2 (x64)` has 1.2 and 64.
fn numbers(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .map(|number| number.split('.').filter(|part| !part.is_empty()).collect::<Vec<_>>())
        .filter(|number| !number.is_empty())
}

/// Whether `text`, such as a name or a path, is only right for `version` because it contains it
/// in full or in part: `App 1.2` for 1.2.3, but not `7-Zip` for 26.06.
pub fn mentions_version(text: &str, version: &str) -> bool {
    let Some(version) = numbers(version).next() else {
        return false;
    };
    numbers(text).any(|number| {
        let shared = number.len().min(version.len());
        number[..shared] == version[..shared]
            && (shared > 1 || number[shared..].iter().chain(&version[shared..]).all(|part| *part == "0"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_compared_as_numbers() {
        // Each one is newer than the one before it.
        let versions = [
            "Unknown", "CLI", "Insiders", "0.9", "1.2-beta", "1.2-rc1", "1.2", "1.2.0.1", "1.9", "1.10-Beta",
            "1.10", "1.10.1", "1.99.3", "1.100.0", "v2.0", "2.0.1", "10", "2024.1", "Latest",
        ];
        for (i, a) in versions.iter().enumerate() {
            for (j, b) in versions.iter().enumerate() {
                assert_eq!(compare(a, b), i.cmp(&j), "{a} {b}");
            }
        }
    }

    #[test]
    fn different_spellings_of_a_version_are_equal() {
        for (a, b) in [("1", "1.0.0"), ("v1.2", "1.2"), ("1.02", "1.2"), ("1.0-RC", "1.0-rc"), ("", "0")] {
            assert_eq!(compare(a, b), Ordering::Equal, "{a} {b}");
        }
        // Too large for a number: text, as in winget.
        assert_eq!(compare("99999999999999999999", "1"), Ordering::Less);
    }

    #[test]
    fn texts_bound_to_a_version() {
        for (text, version) in [
            ("App 1.2.3", "1.2.3"),
            ("App 1.2", "1.2.3"),
            ("App 1.2.3.4 (x64)", "1.2.3"),
            ("app-v1.2.3-win/app.exe", "v1.2.3-beta"),
            (r"%ProgramFiles%\App 2024", "2024"),
            ("App 5", "5.0"),
        ] {
            assert!(mentions_version(text, version), "{text} {version}");
        }
        for (text, version) in [
            ("7-Zip", "26.06"),
            ("App (x64)", "1.2.3"),
            ("App 1", "1.2.3"),
            ("App 11.2.3", "1.2.3"),
            ("Runtime 14.0", "1.4.0"),
            ("App", "latest"),
            ("App 1.0", "latest"),
        ] {
            assert!(!mentions_version(text, version), "{text} {version}");
        }
    }
}
