//! Optional exact, previous-run stall profile. These keys only change which
//! already-drawn pipelines reach the existing startup preload budget first.
//! They never change shader identity, worker limits or the memory floor.
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_KEYS: usize = 128;
const MAX_BYTES: u64 = 16 << 10;

#[derive(Default)]
struct Profile {
    ranks: HashMap<String, usize>,
}

impl Profile {
    fn parse(text: &str, drawn: &HashSet<String>) -> Self {
        let mut result = Self::default();
        for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
            let key = line.trim();
            if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let key = key.to_ascii_lowercase();
            if !drawn.contains(&key) || result.ranks.contains_key(&key) {
                continue;
            }
            let rank = result.ranks.len();
            result.ranks.insert(key, rank);
            if result.ranks.len() == MAX_KEYS {
                break;
            }
        }
        result
    }

    fn read(path: &std::path::Path, drawn: &HashSet<String>) -> io::Result<Self> {
        let mut text = String::new();
        std::fs::File::open(path)?.take(MAX_BYTES + 1).read_to_string(&mut text)?;
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "hot pipeline profile too large"));
        }
        Ok(Self::parse(&text, drawn))
    }

    fn rank(&self, key: &str) -> usize {
        self.ranks.get(key).copied().unwrap_or(usize::MAX)
    }
}

static PROFILE: OnceLock<Profile> = OnceLock::new();
static KEPT: AtomicU64 = AtomicU64::new(0);

/// Load on the title's first creation before any queue lock is acquired.
pub(super) fn init(drawn: &HashSet<String>) -> bool {
    !PROFILE.get_or_init(|| {
        let Some(path) = std::env::var_os("LARP_HOT_PSO_PRELOAD_PROFILE") else {
            return Profile::default();
        };
        match Profile::read(std::path::Path::new(&path), drawn) {
            Ok(profile) => {
                tracing::info!(keys = profile.ranks.len(), "pipelines: exact prior-stall preload profile");
                profile
            }
            Err(error) => {
                tracing::warn!(%error, "pipelines: prior-stall preload profile not used");
                Profile::default()
            }
        }
    }).ranks.is_empty()
}

pub(super) fn active() -> bool {
    PROFILE.get().is_some_and(|p| !p.ranks.is_empty())
}

pub(super) fn rank(key: &str) -> usize {
    PROFILE.get().map_or(usize::MAX, |p| p.rank(key))
}

pub(super) fn contains(key: &str) -> bool {
    rank(key) != usize::MAX
}

pub(super) fn note_kept(key: &str) {
    if contains(key) {
        KEPT.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn kept() -> u64 {
    KEPT.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_drawn_keys_only_ranked_and_capped() {
        let keys: Vec<_> = (1..=MAX_KEYS + 10).map(|n| format!("{n:032x}")).collect();
        let drawn: HashSet<_> = keys.iter().cloned().collect();
        let input = format!("\u{feff}{}\r\n{}\ninvalid\n{:032x}\n{}", keys[15].to_uppercase(),
            keys[15], 0, keys.join("\n"));
        let p = Profile::parse(&input, &drawn);
        assert_eq!(p.ranks.len(), MAX_KEYS);
        assert_eq!(p.rank(&keys[15]), 0);
        assert_eq!(p.rank(&keys[0]), 1);
        assert_eq!(p.rank(&format!("{:032x}", 0)), usize::MAX);
        assert_eq!(p.rank(&keys[MAX_KEYS]), usize::MAX);
        assert!(!p.ranks.contains_key("invalid"));
    }

    #[test]
    fn missing_profile_keys_never_predict_a_new_pipeline() {
        let p = Profile::parse("0123456789abcdef0123456789abcdef\n", &HashSet::new());
        assert!(p.ranks.is_empty());
    }
}