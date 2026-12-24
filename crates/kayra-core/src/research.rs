//! Research reports in the core: start the run in the background, save the report, open it.
//!
//! "Research solid-state batteries" answers at once ("I'm researching ...") and keeps working
//! while you do other things. When the report is ready, Kayra writes
//! `Documents\Kayra Reports\<date> <topic>.md` and `.html`, opens the HTML page and says so.
//! One report runs at a time. The research itself is `kayra_brain::research`: Claude Code with
//! the web tools only.
//!
//! The HTML is made safe on the way: raw HTML in the report (which comes from web pages) is
//! shown as text, and only http, https and mailto links are kept.

use crate::Core;
use kayra_brain::{Depth, ResearchSettings, Researcher};
use kayra_policy::{Action, ActionResult};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::path::PathBuf;
use std::sync::Arc;

/// The researcher and its settings, set by kayra.exe.
pub(crate) struct ResearchSetup {
    pub researcher: Arc<dyn Researcher>,
    pub settings: ResearchSettings,
}

/// `<date> <topic>` with characters Windows forbids in file names removed.
pub(crate) fn file_stem(topic: &str, date: &str) -> String {
    let clean: String = topic
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .take(60)
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    format!("{date} {}", if clean.is_empty() { "Report" } else { clean })
}

fn safe_link(dest: &str) -> bool {
    let d = dest.trim().to_ascii_lowercase();
    d.starts_with("https://")
        || d.starts_with("http://")
        || d.starts_with("mailto:")
        || d.starts_with('#')
}

/// The report as a self-contained HTML page (light and dark), safe to open from disk.
pub(crate) fn markdown_to_html(title: &str, markdown: &str) -> String {
    let parser = Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    );
    let events = parser.map(|event| match event {
        // Raw HTML from the web is shown, never run.
        Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) if !safe_link(&dest_url) => Event::Start(Tag::Link {
            link_type,
            dest_url: "#".into(),
            title,
            id,
        }),
        Event::Start(Tag::Image { dest_url, .. }) => Event::Text(dest_url),
        other => other,
    });
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, events);
    let title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>{title}</title>
<style>
:root {{ color-scheme: light dark; --fg: #1d1d1f; --bg: #fbfbfd; --muted: #6e6e73; --accent: #b4690e; }}
@media (prefers-color-scheme: dark) {{ :root {{ --fg: #f2f2f2; --bg: #161617; --muted: #a1a1a6; --accent: #f0a04b; }} }}
body {{ font: 17px/1.6 "Segoe UI", system-ui, sans-serif; color: var(--fg); background: var(--bg); max-width: 760px; margin: 48px auto; padding: 0 24px; }}
h1 {{ font-size: 2em; line-height: 1.2; margin-bottom: 0.2em; }}
h2 {{ margin-top: 1.8em; }}
a {{ color: var(--accent); }}
table {{ border-collapse: collapse; }} td, th {{ border: 1px solid var(--muted); padding: 4px 8px; }}
.made {{ color: var(--muted); font-size: 0.85em; margin-top: 3em; }}
</style>
</head>
<body>
{body}
<p class="made">Researched by Kayra with Claude. Check important facts in the sources.</p>
</body>
</html>
"#
    )
}

impl Core {
    /// Lets kayra.exe give the core its researcher (Claude Code with web tools).
    pub fn set_researcher(&self, researcher: Arc<dyn Researcher>, settings: ResearchSettings) {
        let _ = self.research.set(ResearchSetup {
            researcher,
            settings,
        });
    }

    /// Lets the core start background work (research) that outlives one request.
    pub fn enable_background(self: &Arc<Self>) {
        let _ = self.me.set(Arc::downgrade(self));
    }

    /// Waits for the running report, if any (tests, and a clean exit).
    pub async fn wait_for_research(&self) {
        let job = self.research_job.lock().expect("research").take();
        if let Some((_, handle)) = job {
            let _ = handle.await;
        }
    }

    fn reports_dir(&self) -> PathBuf {
        let configured = self
            .research
            .get()
            .map(|r| r.settings.folder.trim().to_owned())
            .unwrap_or_default();
        if !configured.is_empty() {
            return PathBuf::from(configured);
        }
        dirs::document_dir()
            .map(|d| d.join("Kayra Reports"))
            .or_else(|| self.paths.get().map(|p| p.data_dir.join("Reports")))
            .unwrap_or_else(|| std::env::temp_dir().join("Kayra Reports"))
    }

    fn save_report(&self, topic: &str, markdown: &str) -> Result<PathBuf, String> {
        let dir = self.reports_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = file_stem(topic, &chrono::Local::now().format("%Y-%m-%d").to_string());
        let mut md = dir.join(format!("{stem}.md"));
        let mut n = 2;
        while md.exists() {
            md = dir.join(format!("{stem} ({n}).md"));
            n += 1;
        }
        let html = md.with_extension("html");
        let title = markdown
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .unwrap_or(topic)
            .trim()
            .to_owned();
        std::fs::write(&md, markdown).map_err(|e| e.to_string())?;
        std::fs::write(&html, markdown_to_html(&title, markdown)).map_err(|e| e.to_string())?;
        Ok(html)
    }

    pub(crate) fn run_research_action(&self, action: &Action) -> ActionResult {
        let topic = action.target.as_deref().unwrap_or("").trim().to_owned();
        if topic.is_empty() {
            return ActionResult::failed("What should I research?");
        }
        let Some(setup) = self.research.get() else {
            return ActionResult::failed("Research isn't set up in this Kayra.");
        };
        let Some(me) = self.me.get().and_then(std::sync::Weak::upgrade) else {
            return ActionResult::failed("Research needs Kayra running in the background.");
        };
        let mut job = self.research_job.lock().expect("research");
        if let Some((running, handle)) = job.as_ref()
            && !handle.is_finished()
        {
            return ActionResult::failed(format!(
                "I'm still researching {running}. I'll start the next one when it's done."
            ));
        }
        let depth = Depth::parse(action.get("depth").unwrap_or("quick"));
        let researcher = setup.researcher.clone();
        let task_topic = topic.clone();
        let handle = tokio::spawn(async move {
            let core = me;
            match researcher.research(&task_topic, depth).await {
                Ok(markdown) => match core.save_report(&task_topic, &markdown) {
                    Ok(html) => {
                        let open =
                            Action::new("file", "open_report").target(html.display().to_string());
                        let opened = core.gate_from(open, "research").await;
                        core.announce(&if opened.starts_with("Opened") {
                            format!("Your report on {task_topic} is ready. I've opened it.")
                        } else {
                            format!(
                                "Your report on {task_topic} is ready, in your Documents, Kayra Reports folder."
                            )
                        });
                    }
                    Err(e) => core.announce(&format!(
                        "I finished researching {task_topic}, but couldn't save the report: {e}."
                    )),
                },
                Err(e) => core.announce(&format!(
                    "I couldn't finish the research on {task_topic}. {}",
                    e.spoken()
                )),
            }
        });
        *job = Some((topic.clone(), handle));
        ActionResult::ok(match depth {
            Depth::Deep => format!(
                "I'm doing deep research on {topic}. It can take ten minutes or more; I'll tell you when the report is ready."
            ),
            Depth::Quick => format!(
                "I'm researching {topic}. I'll tell you when the report is ready, usually in a few minutes."
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_is_safe() {
        let html = markdown_to_html(
            "Batteries <b>",
            "# Batteries\n\nText [1].\n\n<script>alert(1)</script>\n\n[bad](javascript:alert(1)) [good](https://example.com)\n\n![x](file:///c:/secret.png)",
        );
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains(r#"href="https://example.com""#));
        assert!(!html.contains("<img"));
        assert!(html.contains("<title>Batteries &lt;b&gt;</title>"));
    }

    #[test]
    fn file_names() {
        assert_eq!(
            file_stem("Solid-state batteries?", "2026-12-24"),
            "2026-12-24 Solid-state batteries"
        );
        assert_eq!(file_stem("a/b:c", "d"), "d abc");
        assert_eq!(file_stem("???", "d"), "d Report");
    }
}
