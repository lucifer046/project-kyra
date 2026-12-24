//! Kyra's local router.
//!
//! Every utterance, spoken or typed, comes here first. Lifecycle words and known PC commands
//! are answered with no model and no network, in microseconds. Everything else is handed to
//! the brain, which can still act on the PC only through Kyra's tools and the safety gate.

mod assistant;
mod browser;
mod commands;
mod lifecycle;
mod normalize;

pub use commands::{Command, SiteEntry};
pub use lifecycle::Lifecycle;
pub use normalize::{clean, strip_fillers};

use kyra_policy::Action;

/// Where an utterance goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    /// Nothing to do (empty, or only the wake word).
    Empty,
    Lifecycle(Lifecycle),
    Undo,
    /// A known command, to be checked by the safety gate and run by the hands.
    Action(Action),
    /// Kyra must ask which thing was meant. Spoken as is.
    Clarify(String),
    /// Not a known command: goes to the brain, with the cleaned text.
    Brain(String),
}

/// The local router. Holds only the assistant's name, so the power-target rule recognises a
/// renamed assistant too.
#[derive(Debug, Clone)]
pub struct Router {
    alias: String,
    sites: Vec<SiteEntry>,
    /// Misheard forms of the name ("kira", "keira"): when you start with one ("kira, open
    /// notepad", "hey keira go to sleep"), it counts as Kyra. Elsewhere in a sentence a word
    /// like "cara" stays as it is, since it may be someone's name.
    variants: Vec<String>,
}

impl Default for Router {
    fn default() -> Self {
        Self::new("kyra", Vec::new())
    }
}

impl Router {
    /// `alias` is the assistant's name; `sites` come from the catalogue file.
    pub fn new(alias: &str, sites: Vec<SiteEntry>) -> Self {
        Self {
            alias: alias.trim().to_lowercase(),
            sites,
            variants: Vec::new(),
        }
    }

    /// Adds the misheard forms of the name (`[voice] name_variants`).
    pub fn with_variants(mut self, variants: &[String]) -> Self {
        self.variants = variants
            .iter()
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .collect();
        self
    }

    /// "kira open notepad" -> "kyra open notepad"; only the first word, or the word after a
    /// greeting ("hey", "hi", "okay", "ok").
    fn canonical_name(&self, cleaned: String) -> String {
        let mut words: Vec<&str> = cleaned.split(' ').collect();
        let at = usize::from(matches!(
            words.first(),
            Some(&("hey" | "hi" | "okay" | "ok"))
        ));
        if let Some(w) = words.get(at)
            && self.variants.iter().any(|v| v == w)
        {
            words[at] = "kyra";
        }
        words.join(" ")
    }

    pub fn route(&self, text: &str) -> Route {
        let cleaned = clean(text);
        let cleaned = if self.alias != "kyra" && !self.alias.is_empty() {
            // Treat a renamed assistant's name like "kyra" for the phrase tables.
            cleaned
                .split(' ')
                .map(|w| if w == self.alias { "kyra" } else { w })
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            cleaned
        };
        let cleaned = self.canonical_name(cleaned);
        if cleaned.is_empty() {
            return Route::Empty;
        }
        if let Some(lc) = lifecycle::match_lifecycle(&cleaned) {
            return Route::Lifecycle(lc);
        }
        let core = strip_fillers(&cleaned);
        if core.is_empty() {
            return Route::Empty;
        }
        if let Some(lc) = lifecycle::match_lifecycle(&core) {
            return Route::Lifecycle(lc);
        }
        match commands::match_command(&core, &self.alias, &self.sites) {
            Some(Command::Action(a)) => Route::Action(a),
            Some(Command::Undo) => Route::Undo,
            Some(Command::Clarify(q)) => Route::Clarify(q),
            Some(Command::QuitKyra) => Route::Lifecycle(Lifecycle::Quit),
            None => Route::Brain(core),
        }
    }

    /// Live suggestions for a typed prefix, for the command bar (milestone 4) and the console.
    pub fn suggestions(prefix: &str) -> Vec<&'static str> {
        const EXAMPLES: &[&str] = &[
            "open notepad",
            "close notepad",
            "open youtube",
            "set volume to 30%",
            "volume up",
            "volume down",
            "mute",
            "unmute",
            "set brightness to 50%",
            "brightness up",
            "brightness down",
            "snap left",
            "snap right",
            "minimize",
            "maximize",
            "show desktop",
            "take a screenshot",
            "set a timer for 1 minute",
            "cancel the timer",
            "battery status",
            "what time is it",
            "system info",
            "lock my computer",
            "turn off wifi",
            "turn on wifi",
            "play",
            "next song",
            "previous song",
            "list my tabs",
            "switch to the youtube tab",
            "close this tab",
            "close all other tabs",
            "reopen the tab i closed",
            "mute this tab",
            "browser status",
            "undo",
            "go to sleep",
            "wake up",
            "exit",
        ];
        let p = clean(prefix);
        EXAMPLES
            .iter()
            .copied()
            .filter(|e| e.contains(p.as_str()))
            .take(8)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misheard_names_at_the_start() {
        let r = Router::default().with_variants(&["kira".into(), "cara".into()]);
        assert_eq!(
            r.route("Kira, go to sleep"),
            Route::Lifecycle(Lifecycle::Sleep)
        );
        assert_eq!(
            r.route("hey kira go to sleep"),
            Route::Lifecycle(Lifecycle::Sleep)
        );
        // Later in a sentence, a name stays a name.
        assert_eq!(
            r.route("what did cara say about the trip"),
            Route::Brain("what did cara say about the trip".into())
        );
    }

    #[test]
    fn full_sentences() {
        let r = Router::default();
        assert_eq!(
            r.route("Kyra, could you open Notepad for me?"),
            Route::Action(Action::new("app", "open").target("notepad"))
        );
        assert_eq!(
            r.route("Hey Kyra, go to sleep."),
            Route::Lifecycle(Lifecycle::Sleep)
        );
        assert_eq!(r.route("Stop!"), Route::Lifecycle(Lifecycle::Interrupt));
        assert_eq!(r.route("  "), Route::Empty);
        assert_eq!(r.route("Hey Kyra"), Route::Empty);
        assert_eq!(
            r.route("Tell me a fun fact about space."),
            Route::Brain("tell me a fun fact about space".into())
        );
        assert_eq!(
            r.route("Set volume to 30%."),
            Route::Action(Action::new("media", "set_volume").param("level", "30"))
        );
    }

    #[test]
    fn renamed_assistant() {
        let r = Router::new("Vega", Vec::new());
        assert_eq!(
            r.route("vega go to sleep"),
            Route::Lifecycle(Lifecycle::Sleep)
        );
        assert_eq!(r.route("shut down vega"), Route::Lifecycle(Lifecycle::Quit));
    }

    #[test]
    fn suggestions_filter() {
        assert!(Router::suggestions("vol").iter().all(|s| s.contains("vol")));
        assert!(!Router::suggestions("vol").is_empty());
    }
}
