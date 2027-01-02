//! All that can be asked of the one that runs as root, and what it answers.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Container,
    Image,
    Volume,
    Network,
}

/// What can be thrown away all at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Waste {
    /// Those that are stopped.
    Containers,
    /// Those that no container uses.
    Images,
    /// What is kept to build faster.
    Build,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    /// The containers, images, volumes and networks there are.
    Look,
    /// What they take up. With big volumes it takes a while.
    Space,
    /// What those containers are using right now.
    Load(Vec<String>),
    /// All there is to know about a container.
    Inspect(String),
    /// The last lines that a container wrote.
    Logs(String),
    Start(String),
    Stop(String),
    Restart(String),
    Remove(Kind, String),
    Clean(Waste),
    /// To be told each time something changes.
    Watch,
}

impl Ask {
    /// Whether it changes something.
    pub fn changes(&self) -> bool {
        matches!(self, Self::Start(_) | Self::Stop(_) | Self::Restart(_) | Self::Remove(..) | Self::Clean(_))
    }
}

/// Why something could not be done. Without a code, Docker did not even answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrong {
    pub code: Option<u16>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    /// The first thing it says: the password was right.
    Hello,
    Answer(Ask, Result<Value, Wrong>),
    /// Something is not as it was.
    Changed,
    /// Docker was stopped.
    Gone,
}

/// Names and numbers as Docker gives them. They end up in an address, so nothing else gets in.
pub fn is_name(s: &str, kind: Kind) -> bool {
    let plain = |part: &str| !part.is_empty() && !part.bytes().all(|b| b == b'.') && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-:@".contains(&b));
    // Only images have them: `ghcr.io/somebody/something:1.0`
    let parts = s.split('/').count();
    s.len() <= 400 && (parts == 1 || kind == Kind::Image) && s.split('/').all(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_get_in() {
        for good in ["busybox:latest", "ghcr.io/a/b_c:1.0", "localhost:5000/x@sha256:00ff", "sha256:850f8d5d"] {
            assert!(is_name(good, Kind::Image), "{good}");
        }
        for bad in ["", "..", "a/../../containers/b", "/a", "a/", "a?force=1", "a b", "a\r\nb", "a%2e", "ñ"] {
            assert!(!is_name(bad, Kind::Image), "{bad}");
        }
        assert!(is_name("shop_data", Kind::Volume) && !is_name("shop/data", Kind::Volume));
    }

    #[test]
    fn there_and_back() {
        for ask in [Ask::Look, Ask::Load(vec!["a".into()]), Ask::Remove(Kind::Volume, "data".into()), Ask::Clean(Waste::Build)] {
            let said = Said::Answer(ask, Err(Wrong { code: Some(409), text: "in use\n".into() }));
            let line = serde_json::to_string(&said).unwrap();
            assert!(!line.contains('\n'));
            assert_eq!(serde_json::from_str::<Said>(&line).unwrap(), said);
        }
    }
}
