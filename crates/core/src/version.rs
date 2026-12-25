use std::fmt;
use std::str::FromStr;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self { major, minor, patch }
    }
}

impl FromStr for Version {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> anyhow::Result<Self> {
        let numbers = text
            .split('.')
            .map(|part| match part.bytes().all(|byte| byte.is_ascii_digit()) {
                true => part.parse().ok(),
                false => None,
            })
            .collect::<Option<Vec<u64>>>()
            .with_context(|| format!("invalid version {text}"))?;
        let [major, minor, patch] = numbers[..] else {
            bail!("invalid version {text}");
        };
        Ok(Self { major, minor, patch })
    }
}

impl TryFrom<String> for Version {
    type Error = anyhow::Error;

    fn try_from(text: String) -> anyhow::Result<Self> {
        text.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_each_part_as_a_number() {
        assert!(Version::new(3, 1, 1) > Version::new(3, 0, 99));
        assert!(Version::new(3, 10, 0) > Version::new(3, 9, 9));
    }

    #[test]
    fn accepts_only_three_plain_numbers() {
        assert_eq!("3.3.1".parse::<Version>().unwrap(), Version::new(3, 3, 1));
        for text in ["3.3", "3.3.1.0", "v3.3.1", "3.+3.1", "3..1", "3.3.1-beta", ""] {
            assert!(text.parse::<Version>().is_err(), "{text}");
        }
    }
}
