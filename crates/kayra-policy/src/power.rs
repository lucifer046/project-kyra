//! "Shut down" names two different operations: ending Kayra, or ending the user's session.
//! A destructive power verb therefore needs an explicit target. Nothing infers the computer.
//!
//! Observed live in the Python version: the malformed transcript "Shutdown the engine car"
//! became a computer-shutdown prompt because of a substring test. Whole words only here, and
//! the default is Ambiguous.

/// Whose power a request is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerTarget {
    Computer,
    Kayra,
    Ambiguous,
}

impl PowerTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            PowerTarget::Computer => "computer",
            PowerTarget::Kayra => "kayra",
            PowerTarget::Ambiguous => "ambiguous",
        }
    }
}

/// Words that unambiguously name the machine. "system" is deliberately absent.
const COMPUTER_WORDS: &[&str] = &[
    "computer",
    "pc",
    "laptop",
    "desktop",
    "machine",
    "windows",
    "notebook",
    "workstation",
    "device",
];

/// Words that name Kayra. A power request naming one of these must never touch the machine.
const KAYRA_WORDS: &[&str] = &[
    "kayra",
    "engine",
    "assistant",
    "yourself",
    "you",
    "program",
    "app",
    "application",
    "bot",
];

/// Whole-word resolution. Naming both is ambiguous too ("shut down Kayra and the computer").
/// `assistant_alias` folds a renamed assistant into the Kayra set.
pub fn resolve_power_target(text: &str, assistant_alias: &str) -> PowerTarget {
    let lowered = text.to_lowercase();
    let words: Vec<&str> = lowered
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return PowerTarget::Ambiguous;
    }
    let alias = assistant_alias.trim().to_lowercase();
    let names_computer = words.iter().any(|w| COMPUTER_WORDS.contains(w));
    let names_kayra = words
        .iter()
        .any(|w| KAYRA_WORDS.contains(w) || (!alias.is_empty() && *w == alias));
    match (names_computer, names_kayra) {
        (true, false) => PowerTarget::Computer,
        (false, true) => PowerTarget::Kayra,
        _ => PowerTarget::Ambiguous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_car_is_not_the_computer() {
        assert_eq!(
            resolve_power_target("shutdown the engine car", "kayra"),
            PowerTarget::Kayra
        );
    }

    #[test]
    fn computer_is_named() {
        assert_eq!(
            resolve_power_target("shut down my computer", "kayra"),
            PowerTarget::Computer
        );
        assert_eq!(
            resolve_power_target("restart the PC", "kayra"),
            PowerTarget::Computer
        );
    }

    #[test]
    fn whole_words_only() {
        assert_eq!(
            resolve_power_target("shut down the pcap capture", "kayra"),
            PowerTarget::Ambiguous
        );
    }

    #[test]
    fn both_or_neither_is_ambiguous() {
        assert_eq!(
            resolve_power_target("shut down", "kayra"),
            PowerTarget::Ambiguous
        );
        assert_eq!(
            resolve_power_target("shut down kayra and the computer", "kayra"),
            PowerTarget::Ambiguous
        );
    }

    #[test]
    fn alias_counts_as_kayra() {
        assert_eq!(
            resolve_power_target("shut down vega", "Vega"),
            PowerTarget::Kayra
        );
    }
}
