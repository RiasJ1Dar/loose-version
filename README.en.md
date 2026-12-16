# loose-version

[![crates.io](https://img.shields.io/crates/v/loose-version.svg)](https://crates.io/crates/loose-version)
[![docs.rs](https://docs.rs/loose-version/badge.svg)](https://docs.rs/loose-version)
[![license](https://img.shields.io/crates/l/loose-version.svg)](#license)

Compare loose version strings — the kind tool vendors actually publish.
No dependencies.

```toml
[dependencies]
loose-version = "0.1"
```

```rust
use loose_version::{compare, is_newer, max_version};
use std::cmp::Ordering;

assert_eq!(compare("25.0.5.0", "25.0.5"), Ordering::Equal);
assert_eq!(compare("v1.139.0", "1.139.0"), Ordering::Equal);
assert_eq!(compare("1.10", "1.9"), Ordering::Greater);

// An update check.
assert_eq!(is_newer(Some("6.8"), Some("6.6")), Some(true));

// The installed "version" has no digits, so the answer is unknown — not false.
assert_eq!(is_newer(Some("6.8"), Some("local build")), None);

let tags = ["41.78", "42.23.0", "42.9.1"].map(String::from);
assert_eq!(max_version(tags), Some("42.23.0".to_string()));
```

## Why

Semantic versioning is a promise many projects never made. Release pages carry
`v1.139.0`, `25.0.5.1+2`, `5.4.0.20240606`, `6.8` — and an update checker still
has to answer one question: is the published version newer than the one on
disk? A semver parser refuses most of those strings; this crate compares them.

## How a version is read

Each string becomes a key: the digit groups before `+`, then the groups after.

| Rule | Effect |
|---|---|
| Every run of digits is one arbitrary-precision number | `99999999999999999999.1 > 99999999999999999999`, no overflow |
| Non-digits only separate groups | `v1.139.0` == `1.139.0` == `release-1.139.0` |
| At most the first six groups are read | a long date-and-hash tail cannot decide the comparison |
| Trailing zero groups of the release part are dropped | `25.0.5.0` == `25.0.5` |
| The part after `+` is a tie-breaker only | `25.0.5+8 < 25.0.5.1+2`, but `25.0.5+9 > 25.0.5+8` |
| A string with no digits gives an empty key | it sorts below every numbered version |

`is_newer` returns `Option<bool>`: `None` means *unknown* — a version is
missing, or the installed one has no digits at all (`local`, `nightly`). A
checker that treats unknown as "up to date" hides real updates; one that
treats it as "newer" nags forever. The answer is a third value.

## What this crate is not

It does not parse semver, and it does not know that a pre-release ranks
*below* its release. Digits in a suffix are just another group, so
`1.0.0-rc1 > 1.0.0` here, where semver says the opposite (`1.0.0-beta` and
`1.0.0` do compare equal, because `beta` carries no digits). If your inputs
really are semver, use [`semver`](https://crates.io/crates/semver) — it will
tell you more. This crate is for the messier half of the world.

## Origin

Extracted from the update checker of
[modhub](https://github.com/RiasJ1Dar/modhub), where it decides whether a
published tool release is newer than the copy on disk, across registries that
each spell versions their own way.

## License

MIT OR Apache-2.0, at your option.
