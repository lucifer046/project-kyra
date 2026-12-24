//! Saved page recipes: "remember how to do this" after Claude has done a job on a site, and
//! "run the timesheet recipe" next time.
//!
//! A recipe is the site, what it's for, and the steps as the page agent took them, by each
//! element's name (numbers change from one visit to the next). They live in
//! `%APPDATA%\Kayra\recipes.toml`: readable, hand-editable, included in backups.
//!
//! Replaying is plain and fast: each step becomes a `browser.page_act` found by its name, and
//! goes through the safety gate like any other action. A step that needs your yes stops the
//! replay and asks; your yes runs that step and the rest continue on their own. A step that
//! can't be found (the site changed) stops the replay and says where, so Claude can finish
//! the job by looking at the page, which is the "AI decides" half: recipes are a shortcut,
//! never the only way.

use crate::Core;
use kayra_policy::{Action, ActionResult, Risk, Status};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most steps in one recipe.
pub const MAX_STEPS: usize = 40;
const OPS: &[&str] = &[
    "click", "type", "select", "check", "uncheck", "press", "scroll",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// What you call it: "submit my timesheet".
    pub name: String,
    /// The site's address without https:// ("timesheets.example.com").
    pub site: String,
    /// What it does, in a sentence.
    #[serde(default)]
    pub goal: String,
    /// Where it starts; opened first when Chrome is somewhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_url: Option<String>,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub created: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// click, type, select, check, uncheck, press or scroll.
    pub op: String,
    /// The element's name as the page agent saw it (empty for scroll).
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
}

impl Step {
    /// The page action this step replays as.
    pub fn action(&self) -> Action {
        let mut a = Action::new("browser", "page_act").param("op", self.op.as_str());
        if !self.name.is_empty() {
            a = a.target(self.name.as_str());
        }
        for (key, value) in [
            ("text", &self.text),
            ("key", &self.key),
            ("direction", &self.direction),
        ] {
            if let Some(v) = value {
                a = a.param(key, v.as_str());
            }
        }
        a
    }

    fn describe(&self) -> String {
        match self.op.as_str() {
            "type" => format!(
                "type \"{}\" into {}",
                self.text.as_deref().unwrap_or(""),
                self.name
            ),
            "select" => format!(
                "choose {} in {}",
                self.text.as_deref().unwrap_or(""),
                self.name
            ),
            "scroll" => format!("scroll {}", self.direction.as_deref().unwrap_or("down")),
            "press" => format!(
                "press {} in {}",
                self.key.as_deref().unwrap_or("Enter"),
                self.name
            ),
            op => format!("{op} {}", self.name),
        }
    }
}

impl Recipe {
    /// Checks a recipe before it is saved. Steps the gate would refuse are refused here.
    pub fn validated(mut self) -> Result<Self, String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            return Err("a recipe needs a name".into());
        }
        let site = self
            .site
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("")
            .to_lowercase();
        if site.is_empty() || !site.contains('.') {
            return Err("a recipe needs the site's address".into());
        }
        self.site = site;
        if let Some(url) = &self.start_url
            && !kayra_bridge::actions::is_web_address(url)
        {
            return Err("the start address must be an ordinary web address".into());
        }
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            return Err(format!("a recipe has 1 to {MAX_STEPS} steps"));
        }
        for (i, step) in self.steps.iter().enumerate() {
            if !OPS.contains(&step.op.as_str()) {
                return Err(format!("step {} has an unknown kind: {}", i + 1, step.op));
            }
            if step.op != "scroll" && step.name.trim().is_empty() {
                return Err(format!("step {} doesn't say which element", i + 1));
            }
            let verdict = kayra_policy::classify(&step.action());
            if verdict.risk == Risk::Deny {
                return Err(format!("step {} isn't allowed: {}", i + 1, verdict.reason));
            }
        }
        Ok(self)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RecipeFile {
    #[serde(default, rename = "recipe")]
    recipes: Vec<Recipe>,
}

/// The recipes, kept in `recipes.toml` (or in memory for tests).
#[derive(Debug, Default)]
pub struct RecipeBook {
    path: Option<PathBuf>,
    recipes: Vec<Recipe>,
}

impl RecipeBook {
    pub fn open(path: PathBuf) -> (Self, Option<String>) {
        let mut book = Self {
            path: Some(path),
            recipes: Vec::new(),
        };
        let error = book.reload().err();
        (book, error)
    }

    /// Reads the file again (it may have been edited by hand).
    fn reload(&mut self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let file: RecipeFile =
                    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                self.recipes = file.recipes;
                Ok(())
            }
            Err(_) => {
                self.recipes.clear();
                Ok(())
            }
        }
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = toml::to_string_pretty(&RecipeFile {
            recipes: self.recipes.clone(),
        })
        .map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn list(&mut self) -> &[Recipe] {
        let _ = self.reload();
        &self.recipes
    }

    pub fn find(&mut self, name: &str) -> Option<Recipe> {
        let want = clean(name);
        let _ = self.reload();
        self.recipes
            .iter()
            .find(|r| clean(&r.name) == want)
            .cloned()
    }

    /// Adds a recipe, replacing one with the same name.
    pub fn put(&mut self, recipe: Recipe) -> Result<(), String> {
        let _ = self.reload();
        let want = clean(&recipe.name);
        self.recipes.retain(|r| clean(&r.name) != want);
        self.recipes.push(recipe);
        self.save()
    }

    pub fn remove(&mut self, name: &str) -> Result<bool, String> {
        let _ = self.reload();
        let want = clean(name);
        let before = self.recipes.len();
        self.recipes.retain(|r| clean(&r.name) != want);
        if self.recipes.len() == before {
            return Ok(false);
        }
        self.save().map(|_| true)
    }
}

fn clean(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .trim_start_matches("the ")
        .trim_start_matches("my ")
        .trim_end_matches(" recipe")
        .trim()
        .to_owned()
}

/// Where a replay waits for your yes.
#[derive(Debug, Clone)]
pub(crate) struct Resume {
    pub recipe: String,
    pub next: usize,
    pub fingerprint: String,
}

/// The pause between two replayed steps, so the page can react.
const BETWEEN_STEPS: std::time::Duration = std::time::Duration::from_millis(700);

impl Core {
    /// Opens `recipes.toml`. Returns a description of a broken file.
    pub fn load_recipes(&self, path: PathBuf) -> Option<String> {
        let (book, error) = RecipeBook::open(path);
        *self.recipes.lock().expect("recipes") = book;
        error
    }

    /// `recipe.save`, `recipe.list`, `recipe.delete`, `recipe.run`.
    pub(crate) async fn run_recipe_action(&self, action: &Action) -> ActionResult {
        let name = action.target.as_deref().unwrap_or("").trim();
        match action.verb.as_str() {
            "save" => {
                let recipe = action
                    .get("recipe")
                    .and_then(|j| serde_json::from_str::<Recipe>(j).ok());
                let Some(mut recipe) = recipe else {
                    return ActionResult::failed("The recipe could not be read.");
                };
                recipe.created = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                let recipe = match recipe.validated() {
                    Ok(r) => r,
                    Err(e) => {
                        return ActionResult::failed(format!("I can't save that recipe: {e}."));
                    }
                };
                let (n, site, title) =
                    (recipe.steps.len(), recipe.site.clone(), recipe.name.clone());
                match self.recipes.lock().expect("recipes").put(recipe) {
                    Ok(()) => ActionResult::ok(format!(
                        "Saved the recipe \"{title}\" for {site}, {n} step{}. Say run the {title} recipe next time.",
                        if n == 1 { "" } else { "s" }
                    )),
                    Err(e) => ActionResult::failed(format!("I couldn't save it: {e}")),
                }
            }
            "list" => {
                let site = action.get("site").map(str::to_lowercase);
                let mut book = self.recipes.lock().expect("recipes");
                let lines: Vec<String> = book
                    .list()
                    .iter()
                    .filter(|r| {
                        site.as_deref()
                            .is_none_or(|s| r.site.contains(s) || s.contains(&r.site))
                    })
                    .map(|r| {
                        format!(
                            "{} ({}, {} steps): {}",
                            r.name,
                            r.site,
                            r.steps.len(),
                            r.goal
                        )
                    })
                    .collect();
                if lines.is_empty() {
                    ActionResult::ok("There are no saved recipes.")
                } else {
                    ActionResult::ok(lines.join("\n"))
                }
            }
            "show" => match self.recipes.lock().expect("recipes").find(name) {
                Some(r) => {
                    let steps: Vec<String> = r
                        .steps
                        .iter()
                        .enumerate()
                        .map(|(i, s)| format!("{}. {}", i + 1, s.describe()))
                        .collect();
                    ActionResult::ok(format!(
                        "{} on {}: {}\n{}",
                        r.name,
                        r.site,
                        r.goal,
                        steps.join("\n")
                    ))
                }
                None => ActionResult::not_found(format!("There's no recipe called {name}.")),
            },
            "delete" => match self.recipes.lock().expect("recipes").remove(name) {
                Ok(true) => ActionResult::ok(format!("Deleted the {name} recipe.")),
                Ok(false) => ActionResult::not_found(format!("There's no recipe called {name}.")),
                Err(e) => ActionResult::failed(format!("I couldn't change recipes.toml: {e}")),
            },
            "run" => {
                let from = action
                    .get("from_step")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                Box::pin(self.replay(name, from - 1)).await
            }
            other => ActionResult::failed(format!("Kayra has no recipe action called {other}.")),
        }
    }

    /// Replays a recipe from step index `from`.
    pub(crate) async fn replay(&self, name: &str, from: usize) -> ActionResult {
        let Some(recipe) = self.recipes.lock().expect("recipes").find(name) else {
            return ActionResult::not_found(format!("There's no recipe called {name}."));
        };
        if self.browser().is_none() {
            return ActionResult::failed(
                "The Chrome bridge isn't running, so I can't replay recipes.",
            );
        }
        if from == 0 && !self.on_site(&recipe.site).await {
            match &recipe.start_url {
                Some(url) => {
                    let open = Action::new("browser", "tab_navigate").target(url.as_str());
                    let said = self.gate_from(open, "recipe").await;
                    if !self.on_site(&recipe.site).await {
                        tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                    }
                    if !self.on_site(&recipe.site).await {
                        return ActionResult::failed(format!(
                            "I couldn't get Chrome to {} ({said}).",
                            recipe.site
                        ));
                    }
                }
                None => {
                    return ActionResult::failed(format!(
                        "Open {} in Chrome first, then ask again.",
                        recipe.site
                    ));
                }
            }
        }
        let total = recipe.steps.len();
        for (i, step) in recipe.steps.iter().enumerate().skip(from) {
            let action = step.action();
            let verdict = self.verdict(&action, "recipe");
            match verdict.risk {
                Risk::Deny => {
                    return ActionResult::blocked(format!(
                        "I stopped at step {} of {total} ({}): {}.",
                        i + 1,
                        step.describe(),
                        verdict.reason
                    ));
                }
                Risk::Confirm => {
                    *self.recipe_resume.lock().expect("resume") = Some(Resume {
                        recipe: recipe.name.clone(),
                        next: i + 1,
                        fingerprint: action.fingerprint(),
                    });
                    let asked = self.gate_from(action, "recipe").await;
                    return ActionResult::ok(format!("Step {} of {total}: {asked}", i + 1));
                }
                Risk::Allow => {
                    let said = Box::pin(self.run_checked(action)).await;
                    if said.status != Status::Ok {
                        let left: Vec<String> = recipe.steps[i..]
                            .iter()
                            .enumerate()
                            .map(|(k, s)| format!("{}. {}", i + k + 1, s.describe()))
                            .collect();
                        return ActionResult::failed(format!(
                            "The {} recipe stopped at step {} of {total}: {} The page may have changed. Still to do:\n{}",
                            recipe.name,
                            i + 1,
                            said.message,
                            left.join("\n")
                        ));
                    }
                }
            }
            if i + 1 < total {
                tokio::time::sleep(BETWEEN_STEPS).await;
            }
        }
        ActionResult::ok(format!(
            "Done: the {} recipe ran all {total} steps.",
            recipe.name
        ))
    }

    /// After you said yes to a recipe's step: carry on with the rest.
    pub(crate) async fn resume_recipe(&self, confirmed: &Action) -> Option<ActionResult> {
        let resume = self.recipe_resume.lock().expect("resume").take()?;
        if resume.fingerprint != confirmed.fingerprint() {
            return None;
        }
        Some(Box::pin(self.replay(&resume.recipe, resume.next)).await)
    }

    /// True when the active tab is on the site.
    async fn on_site(&self, site: &str) -> bool {
        let Some(bridge) = self.browser() else {
            return false;
        };
        bridge
            .call("tabs.active", serde_json::json!({}))
            .await
            .ok()
            .and_then(|t| t.get("url").and_then(|u| u.as_str()).map(str::to_lowercase))
            .is_some_and(|url| url.contains(site))
    }
}
