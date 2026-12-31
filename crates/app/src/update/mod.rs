//! Updates von Arpeo, nur unter Linux: Versionsordner, Umschalten, Rollback und Neustart.

pub mod install;
pub mod relaunch;

use std::fmt;
use std::str::FromStr;

/// Version eines Release, `MAJOR.MINOR.PATCH` mit optionalem `-vorab`. Taugt als Ordnername.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version(String);

impl Version {
    /// Die Version des laufenden Programms.
    pub fn current() -> Self {
        Self(env!("CARGO_PKG_VERSION").to_owned())
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
        let word =
            |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let valid = core.split('.').count() == 3
            && core.split('.').all(number)
            && pre.is_none_or(|p| p.split('.').all(word));
        if valid {
            Ok(Self(text.to_owned()))
        } else {
            Err(format!("„{text}“ ist keine Versionsnummer"))
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
