//! Compare loose version strings — the kind tool vendors actually publish.
//!
//! Semantic versioning is a promise many projects never made. Release pages
//! carry `v1.139.0`, `25.0.5.1+2`, `5.4.0.20240606`, `6.8`, `2024-06-01`, and
//! an update checker still has to answer one question: *is the published
//! version newer than the one on disk?* This crate answers it without
//! demanding that either side be valid semver.
//!
//! # How a version is read
//!
//! A version string is reduced to a [`VersionKey`]: the digit groups before
//! `+`, then the digit groups after it.
//!
//! * Every run of digits becomes one arbitrary-precision number, so
//!   `99999999999999999999.1 > 99999999999999999999` holds and nothing
//!   overflows.
//! * Everything that is not a digit separates groups and is otherwise
//!   ignored, so `v1.139.0`, `1.139.0` and `release-1.139.0` compare equal.
//! * At most the first six groups are read; a date-stamped tail like
//!   `5.4.0.20240606` therefore still compares on the parts that matter.
//! * Trailing zero groups of the release part are dropped, so `25.0.5.0`
//!   equals `25.0.5` — vendors add and drop that zero between releases.
//! * The part after `+` is build metadata: it only breaks a tie, so
//!   `25.0.5+8 < 25.0.5.1+2` (the release part wins) while
//!   `25.0.5+9 > 25.0.5+8`.
//!
//! # Examples
//!
//! ```
//! use loose_version::{compare, is_newer, max_version};
//! use std::cmp::Ordering;
//!
//! assert_eq!(compare("25.0.5.0", "25.0.5"), Ordering::Equal);
//! assert_eq!(compare("v1.139.0", "1.139.0"), Ordering::Equal);
//! assert_eq!(compare("1.10", "1.9"), Ordering::Greater);
//!
//! // An update check: is the release newer than what is installed?
//! assert_eq!(is_newer(Some("6.8"), Some("6.6")), Some(true));
//! assert_eq!(is_newer(Some("6.8"), Some("6.8")), Some(false));
//!
//! // The installed "version" carries no digits, so the answer is unknown.
//! assert_eq!(is_newer(Some("6.8"), Some("local build")), None);
//!
//! // Pick the highest of a list of tags.
//! let tags = ["41.78", "42.23.0", "42.9.1"].map(String::from);
//! assert_eq!(max_version(tags), Some("42.23.0".to_string()));
//! ```
//!
//! # What this crate is not
//!
//! It does not parse semver, and it does not know that a pre-release ranks
//! *below* its release. Digits in a suffix are just another group, so
//! `1.0.0-rc1 > 1.0.0` here, where semver says the opposite. If your inputs
//! really are semver, use [`semver`](https://crates.io/crates/semver) — it
//! will tell you more. This crate is for the messier half of the world, and
//! it has no dependencies.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::cmp::Ordering;

/// How many digit groups are read from one side of a version.
///
/// Six is enough for `major.minor.patch.build.date.counter` and keeps a long
/// date-and-hash tail from deciding the comparison.
const MAX_GROUPS: usize = 6;

/// An arbitrary-precision non-negative integer, held as its decimal digits
/// without leading zeros.
///
/// Comparing by length first and then lexically gives numeric order for any
/// size, so a version with a twenty-digit group is compared, not truncated.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Num(String);

impl Ord for Num {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.cmp(&other.0))
    }
}

impl PartialOrd for Num {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Collects up to [`MAX_GROUPS`] runs of ASCII digits, each stripped of
/// leading zeros.
///
/// Only ASCII digits count. Other Unicode decimal digits are treated as
/// separators, like any other non-digit character: no release scheme in
/// the wild is written in them, and reading them would make `is_newer`
/// disagree with `compare`.
fn digit_groups(s: &str) -> Vec<Num> {
    let mut groups = Vec::new();
    let mut current = String::new();

    // The trailing space flushes the last group without repeating the push.
    for ch in s.chars().chain(std::iter::once(' ')) {
        match ch {
            '0'..='9' => current.push(ch),
            _ if !current.is_empty() => {
                let trimmed = current.trim_start_matches('0');
                groups.push(Num(if trimmed.is_empty() {
                    "0".to_string()
                } else {
                    trimmed.to_string()
                }));
                current.clear();
                if groups.len() == MAX_GROUPS {
                    break;
                }
            }
            _ => {}
        }
    }

    groups
}

/// A version reduced to what can be compared: release groups, then build groups.
///
/// Ordering is lexicographic over the release groups first and the build
/// groups second, which is what makes build metadata a tie-breaker rather
/// than part of the version.
///
/// ```
/// use loose_version::key;
///
/// assert_eq!(key("25.0.5.0"), key("25.0.5"));
/// assert!(key("25.0.5+9") > key("25.0.5+8"));
/// assert!(key("25.0.5.1+2") > key("25.0.5+8"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VersionKey {
    release: Vec<Num>,
    build: Vec<Num>,
}

/// Reduces a version string to its comparable [`VersionKey`].
///
/// A string with no digits at all gives an empty key, which compares below
/// every version that has one.
///
/// ```
/// use loose_version::key;
///
/// assert!(key("1.0") > key("nightly"));
/// assert_eq!(key("nightly"), key("local build"));
/// ```
pub fn key(version: &str) -> VersionKey {
    let (main, build) = version.split_once('+').unwrap_or((version, ""));

    let mut release = digit_groups(main);
    // `25.0.5.0` and `25.0.5` are the same release; vendors add and drop the
    // trailing zero freely, so it must not decide a comparison.
    while release.last().is_some_and(|n| n.0 == "0") {
        release.pop();
    }

    VersionKey {
        release,
        build: digit_groups(build),
    }
}

/// Compares two version strings.
///
/// ```
/// use loose_version::compare;
/// use std::cmp::Ordering;
///
/// assert_eq!(compare("6.6", "6.8"), Ordering::Less);
/// assert_eq!(compare("42.23.0", "42.23.0"), Ordering::Equal);
/// assert_eq!(compare("1.0.1", "1"), Ordering::Greater);
/// ```
pub fn compare(a: &str, b: &str) -> Ordering {
    key(a).cmp(&key(b))
}

/// Answers whether `latest` is newer than `current`, or `None` when it cannot
/// be known.
///
/// The answer is `None` when either side is missing or empty, or when
/// `current` holds no digits at all — a locally built or hand-placed tool
/// reports things like `local`, and claiming an update for it would be a
/// guess, not a comparison.
///
/// ```
/// use loose_version::is_newer;
///
/// assert_eq!(is_newer(Some("6.8"), Some("6.6")), Some(true));
/// assert_eq!(is_newer(Some("6.8"), Some("6.8")), Some(false));
/// assert_eq!(is_newer(Some("6.8"), Some("local")), None);
/// assert_eq!(is_newer(None, Some("1")), None);
/// assert_eq!(is_newer(Some("6.8"), None), None);
/// ```
pub fn is_newer(latest: Option<&str>, current: Option<&str>) -> Option<bool> {
    let latest = latest.filter(|s| !s.is_empty())?;
    let current = current.filter(|s| !s.is_empty())?;

    if !current.chars().any(|ch| ch.is_ascii_digit()) {
        return None;
    }

    Some(key(latest) > key(current))
}

/// Returns the highest version of an iterator, keeping the first of equals.
///
/// Keeping the first means the caller's own order decides ties, so a list
/// that puts the preferred spelling first (`1.0` before `1`) keeps it.
///
/// ```
/// use loose_version::max_version;
///
/// let v = ["1.0", "1", "0.9"].map(String::from);
/// assert_eq!(max_version(v), Some("1.0".to_string()));
/// assert_eq!(max_version(Vec::<String>::new()), None);
/// ```
pub fn max_version<I: IntoIterator<Item = String>>(versions: I) -> Option<String> {
    let mut best: Option<(VersionKey, String)> = None;

    for candidate in versions {
        let candidate_key = key(&candidate);
        match &best {
            Some((best_key, _)) if candidate_key <= *best_key => {}
            _ => best = Some((candidate_key, candidate)),
        }
    }

    best.map(|(_, version)| version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_part_decides_before_build_metadata() {
        assert_eq!(compare("25.0.5+8", "25.0.5.1+2"), Ordering::Less);
        assert_eq!(compare("25.0.5+9", "25.0.5+8"), Ordering::Greater);
        assert_eq!(compare("25.0.5+8", "25.0.5"), Ordering::Greater);
    }

    #[test]
    fn trailing_zero_groups_do_not_count() {
        assert_eq!(compare("25.0.5.0", "25.0.5"), Ordering::Equal);
        assert_eq!(compare("1.0.0.0.0", "1"), Ordering::Equal);
        assert_eq!(compare("1.0.1", "1"), Ordering::Greater);
    }

    #[test]
    fn non_digits_only_separate() {
        assert_eq!(compare("v1.139.0", "1.139.0"), Ordering::Equal);
        assert_eq!(compare("release-2.1", "2_1"), Ordering::Equal);
        assert_eq!(compare("2024.06 build", "2024-06"), Ordering::Equal);
    }

    /// Documented limitation, not an accident: digits in a pre-release suffix
    /// are read as one more group, so a release candidate outranks its own
    /// release. Semver says the opposite; use the `semver` crate if that
    /// matters to you.
    #[test]
    fn pre_release_suffixes_rank_above_the_release() {
        assert_eq!(compare("1.0.0-rc1", "1.0.0"), Ordering::Greater);
        assert_eq!(compare("1.0.0-rc2", "1.0.0-rc1"), Ordering::Greater);
        // Without digits there is nothing to add, so these are equal.
        assert_eq!(compare("1.0.0-beta", "1.0.0"), Ordering::Equal);
    }

    #[test]
    fn numbers_compare_numerically_at_any_size() {
        assert_eq!(compare("1.10", "1.9"), Ordering::Greater);
        assert_eq!(compare("1.010", "1.10"), Ordering::Equal);
        assert_eq!(
            compare("99999999999999999999.1", "99999999999999999999"),
            Ordering::Greater
        );
    }

    #[test]
    fn only_the_first_six_groups_are_read() {
        // The seventh group is not read, so these are equal.
        assert_eq!(compare("1.2.3.4.5.6.7", "1.2.3.4.5.6.999"), Ordering::Equal);
        assert_eq!(compare("5.4.0.20240606", "5.4.0.20240606"), Ordering::Equal);
        assert_eq!(
            compare("5.4.0.20240607", "5.4.0.20240606"),
            Ordering::Greater
        );
    }

    #[test]
    fn versions_without_digits_sort_below_every_number() {
        assert_eq!(compare("nightly", "local build"), Ordering::Equal);
        assert_eq!(compare("1.0", "nightly"), Ordering::Greater);
        assert_eq!(compare("0", "nightly"), Ordering::Equal);
    }

    #[test]
    fn non_ascii_digits_are_separators_not_digits() {
        // Arabic-Indic digits carry no groups, so the key is empty and the
        // version sorts below every numbered one.
        assert_eq!(compare("\u{661}\u{662}", "12"), Ordering::Less);
        assert_eq!(compare("\u{661}\u{662}", "nightly"), Ordering::Equal);
        // And `is_newer` agrees with `compare` about what counts as a digit.
        assert_eq!(is_newer(Some("12"), Some("\u{661}\u{662}")), None);
    }

    #[test]
    fn is_newer_reports_unknown_rather_than_guessing() {
        assert_eq!(is_newer(Some("6.8"), Some("6.6")), Some(true));
        assert_eq!(is_newer(Some("6.8"), Some("6.8")), Some(false));
        assert_eq!(is_newer(Some("6.6"), Some("6.8")), Some(false));
        assert_eq!(is_newer(Some("6.8"), Some("local")), None);
        assert_eq!(is_newer(None, Some("1")), None);
        assert_eq!(is_newer(Some("6.8"), None), None);
        assert_eq!(is_newer(Some(""), Some("1")), None);
        assert_eq!(
            is_newer(Some("5.4.0.20240606"), Some("5.4.0.20240606")),
            Some(false)
        );
    }

    #[test]
    fn max_version_keeps_the_first_of_equals() {
        let v = ["1.0", "1", "0.9"].map(String::from);
        assert_eq!(max_version(v), Some("1.0".to_string()));

        let v = ["41.78", "42.23.0", "42.9.1"].map(String::from);
        assert_eq!(max_version(v), Some("42.23.0".to_string()));

        assert_eq!(max_version(Vec::<String>::new()), None);
    }

    #[test]
    fn key_is_usable_as_a_sort_key() {
        let mut v = vec!["1.10", "1.9", "1.10.1", "v2"];
        v.sort_by_key(|s| key(s));
        assert_eq!(v, vec!["1.9", "1.10", "1.10.1", "v2"]);
    }
}
