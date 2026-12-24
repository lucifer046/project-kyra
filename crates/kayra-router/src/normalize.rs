//! Text clean-up shared by every matcher.

/// Lowercases, drops punctuation and apostrophes ("what's" -> "whats"), maps "%" to
/// " percent" and collapses whitespace.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\'' | '\u{2019}' => {}
            '%' => out.push_str(" percent "),
            c if c.is_alphanumeric() || c == '.' || c == ':' || c == '/' || c == '-' => {
                out.extend(c.to_lowercase())
            }
            _ => out.push(' '),
        }
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Sentence-final dots are punctuation; dots inside words stay ("youtube.com").
    joined
        .split(' ')
        .map(|w| w.trim_end_matches('.').trim_start_matches('.'))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

const LEADING_FILLERS: &[&str] = &[
    "hey kayra",
    "ok kayra",
    "okay kayra",
    "hi kayra",
    "kayra",
    "hey",
    "okay",
    "ok",
    "so",
    "please",
    "can you",
    "could you",
    "would you",
    "will you",
    "i want you to",
    "i need you to",
    "i want to",
    "lets",
    "let us",
    "go ahead and",
    "just",
    "now",
];

const TRAILING_FILLERS: &[&str] = &[
    "please",
    "for me",
    "now",
    "kayra",
    "right now",
    "thanks",
    "thank you",
];

/// Strips politeness and the wake word from both ends: "Kayra, could you please open
/// notepad for me" -> "open notepad".
pub fn strip_fillers(text: &str) -> String {
    let mut s = text.trim().to_owned();
    loop {
        let before = s.clone();
        for f in LEADING_FILLERS {
            if s == *f {
                s.clear();
            } else if let Some(rest) = s.strip_prefix(&format!("{f} ")) {
                s = rest.to_owned();
            }
        }
        for f in TRAILING_FILLERS {
            if let Some(rest) = s.strip_suffix(&format!(" {f}")) {
                s = rest.to_owned();
            }
        }
        if s == before {
            return s;
        }
    }
}

/// Removes a leading article or possessive: "the volume" -> "volume".
pub fn strip_article(text: &str) -> &str {
    for a in ["the ", "my ", "a ", "an ", "this ", "that "] {
        if let Some(rest) = text.strip_prefix(a) {
            return rest;
        }
    }
    text
}

/// "30", "thirty", "thirty five", "a", "one hundred" -> number. Returns the value and how
/// many words it used.
pub fn parse_number(words: &[&str]) -> Option<(u32, usize)> {
    let first = *words.first()?;
    if let Ok(n) = first.parse::<u32>() {
        return Some((n, 1));
    }
    if let Some(stripped) = first.strip_suffix("percent") {
        if let Ok(n) = stripped.parse::<u32>() {
            return Some((n, 1));
        }
    }
    let unit = |w: &str| -> Option<u32> {
        Some(match w {
            "zero" => 0,
            "a" | "an" | "one" => 1,
            "two" => 2,
            "three" => 3,
            "four" => 4,
            "five" => 5,
            "six" => 6,
            "seven" => 7,
            "eight" => 8,
            "nine" => 9,
            "ten" => 10,
            "eleven" => 11,
            "twelve" => 12,
            "thirteen" => 13,
            "fourteen" => 14,
            "fifteen" => 15,
            "sixteen" => 16,
            "seventeen" => 17,
            "eighteen" => 18,
            "nineteen" => 19,
            "half" => 0,
            _ => return None,
        })
    };
    let tens = |w: &str| -> Option<u32> {
        Some(match w {
            "twenty" => 20,
            "thirty" => 30,
            "forty" => 40,
            "fifty" => 50,
            "sixty" => 60,
            "seventy" => 70,
            "eighty" => 80,
            "ninety" => 90,
            _ => return None,
        })
    };
    if first == "hundred" || (first == "one" && words.get(1) == Some(&"hundred")) {
        return Some((100, if first == "hundred" { 1 } else { 2 }));
    }
    if let Some(t) = tens(first) {
        if let Some(u) = words
            .get(1)
            .and_then(|w| unit(w))
            .filter(|u| (1..10).contains(u))
        {
            return Some((t + u, 2));
        }
        return Some((t, 1));
    }
    if first == "half" {
        return None;
    }
    unit(first).map(|u| (u, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning() {
        assert_eq!(clean("Set volume to 30%."), "set volume to 30 percent");
        assert_eq!(clean("What's the time?"), "whats the time");
        assert_eq!(clean("open youtube.com."), "open youtube.com");
    }

    #[test]
    fn fillers() {
        assert_eq!(
            strip_fillers("kayra could you please open notepad for me"),
            "open notepad"
        );
        assert_eq!(strip_fillers("hey kayra"), "");
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_number(&["thirty", "five", "percent"]), Some((35, 2)));
        assert_eq!(parse_number(&["fifty"]), Some((50, 1)));
        assert_eq!(parse_number(&["a", "minute"]), Some((1, 1)));
        assert_eq!(parse_number(&["30percent"]), Some((30, 1)));
        assert_eq!(parse_number(&["one", "hundred"]), Some((100, 2)));
    }
}
