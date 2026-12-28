//! What Diskos knows about folders. The rules are in `rules.toml`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Something makes it again, nothing of the user is in it.
    Again,
    /// Only the user can decide.
    Yours,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub name: String,
    pub verdict: Verdict,
    pub why: String,
    pub what: String,
    pub gone: String,
    #[serde(default)]
    pub back: String,
    #[serde(default)]
    pub many: String,
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub beside: Vec<String>,
    #[serde(default)]
    pub inside: Vec<String>,
    #[serde(default)]
    pub above: Vec<String>,
    /// All that the maker of the folder puts directly into it. With anything else it is not only theirs.
    #[serde(default)]
    pub only: Vec<String>,
    pub older: Option<u64>,
}

/// A folder that a rule proved.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub verdict: Verdict,
    /// One short line, then the long version.
    pub why: String,
    pub what: String,
    pub gone: String,
    pub back: String,
    pub proof: String,
    /// Only what has not changed for this many days counts.
    pub older: Option<u64>,
    /// The name of one line for all of its kind.
    pub many: String,
}

pub struct Catalog {
    rules: Vec<Rule>,
    /// Folders that are always at the same place.
    fixed: HashMap<String, usize>,
    names: HashSet<String>,
    vars: HashMap<&'static str, String>,
}

/// Windows does not tell apart upper and lower case.
pub(crate) fn key(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase()
}

const VARS: [&str; 7] = ["LOCALAPPDATA", "APPDATA", "USERPROFILE", "PROGRAMDATA", "SYSTEMDRIVE", "SYSTEMROOT", "PROGRAMFILES"];

impl Catalog {
    /// The rules for this computer.
    pub fn new() -> Self {
        Self::with(|name| std::env::var(name).ok())
    }

    pub fn with(var: impl Fn(&str) -> Option<String>) -> Self {
        #[derive(Deserialize)]
        struct File {
            rule: Vec<Rule>,
        }
        let rules = toml::from_str::<File>(include_str!("../rules.toml")).expect("rules.toml is valid").rule;
        let vars: HashMap<_, _> = VARS.into_iter().filter_map(|name| Some((name, var(name)?))).collect();
        let mut fixed = HashMap::new();
        for (i, rule) in rules.iter().enumerate() {
            for path in rule.path.iter().filter_map(|p| expand(p, &vars)) {
                for path in matches(&path) {
                    fixed.entry(key(&path)).or_insert(i);
                }
            }
        }
        let names = rules.iter().filter(|r| !r.folder.is_empty()).map(|r| r.folder.to_lowercase()).collect();
        Self { rules, fixed, names, vars }
    }

    pub(crate) fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// Looks at the folder and around it, and tells what it is. Nothing without a proof.
    pub fn know(&self, path: &Path) -> Option<Known> {
        if let Some(i) = self.fixed.get(&key(path)) {
            return Some(self.known(*i, path, "It is where this is always kept.".into()));
        }
        let name = path.file_name()?.to_string_lossy();
        if let Some(game) = steam(path, &name) {
            return Some(game);
        }
        if !self.names.contains(&name.to_lowercase()) || self.of_a_program(path) {
            return None;
        }
        self.rules.iter().enumerate().filter(|(_, r)| r.folder.eq_ignore_ascii_case(&name)).find_map(|(i, rule)| Some(self.known(i, path, prove(rule, path)?)))
    }

    /// Programs bring folders that look like those of a project. Without them the program is broken.
    fn of_a_program(&self, path: &Path) -> bool {
        let above = path.parent().into_iter().flat_map(Path::components).map(|c| c.as_os_str().to_string_lossy().to_lowercase());
        let data = ["LOCALAPPDATA", "APPDATA", "PROGRAMDATA"].iter().filter_map(|v| self.var(v));
        above.into_iter().any(|name| name.starts_with('.') || name.starts_with("program files")) || data.into_iter().any(|dir| Path::new(&key(path)).starts_with(key(Path::new(dir))))
    }

    fn known(&self, i: usize, path: &Path, proof: String) -> Known {
        let rule = &self.rules[i];
        let parent = path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        Known {
            name: rule.name.replace("{parent}", &parent),
            verdict: rule.verdict,
            why: rule.why.clone(),
            what: rule.what.clone(),
            gone: rule.gone.clone(),
            back: rule.back.clone(),
            proof,
            older: rule.older,
            many: rule.many.clone(),
        }
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether Git keeps something in the folder. It reads the list that Git has of all its files.
// ponytail: looks for the path anywhere in the list, so it may say yes too often, never too rarely in the usual formats (2 and 3).
fn in_git(path: &Path) -> bool {
    let Some(top) = path.ancestors().skip(1).find(|dir| dir.join(".git").exists()) else { return false };
    let git = top.join(".git");
    // In a worktree this is a file that says where the folder is.
    let folder = match std::fs::read_to_string(&git) {
        Ok(text) => top.join(text.trim().trim_start_matches("gitdir:").trim()),
        Err(_) => git,
    };
    let (Ok(list), Ok(inside)) = (std::fs::read(folder.join("index")), path.strip_prefix(top)) else { return false };
    let part = format!("{}/", inside.to_string_lossy().replace('\\', "/")).to_ascii_lowercase();
    list.to_ascii_lowercase().windows(part.len()).any(|w| w == part.as_bytes())
}

/// Every kind of proof that the rule asks for has to be there, and nothing that speaks against it.
fn prove(rule: &Rule, path: &Path) -> Option<String> {
    let parent = path.parent()?;
    if !rule.only.is_empty() {
        let mut names = std::fs::read_dir(path).ok()?.flatten().map(|e| e.file_name());
        if names.any(|name| !rule.only.iter().any(|o| name.eq_ignore_ascii_case(o))) {
            return None;
        }
    }
    let mut proof = Vec::new();
    if !rule.beside.is_empty() {
        proof.push(format!("{} is next to it.", rule.beside.iter().find(|f| parent.join(f).exists())?));
    }
    if !rule.inside.is_empty() {
        proof.push(format!("{} is in it.", rule.inside.iter().find(|f| path.join(f).exists())?));
    }
    if !rule.above.is_empty() {
        let (file, dir) = parent.ancestors().find_map(|dir| Some((rule.above.iter().find(|f| dir.join(f).is_file())?, dir)))?;
        proof.push(if dir == parent { format!("{file} is next to it.") } else { format!("{file} is in {}.", dir.display()) });
    }
    (!proof.is_empty() && !in_git(path)).then(|| proof.join(" "))
}

/// A game, if Steam itself says that it is one.
fn steam(path: &Path, name: &str) -> Option<Known> {
    let common = path.parent().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("common")))?;
    let apps = common.parent().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steamapps")))?;
    for entry in std::fs::read_dir(apps).ok()?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        let value = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(&format!("\"{key}\""))?.trim().strip_prefix('"')?.strip_suffix('"').map(str::to_string));
        if value("installdir").is_some_and(|dir| dir.eq_ignore_ascii_case(name)) {
            return Some(Known {
                name: value("name").unwrap_or(name.into()),
                verdict: Verdict::Yours,
                why: "Steam can download it again".into(),
                what: "A game that Steam installed.".into(),
                gone: "You download it again before you can play. Some games keep saves only on this computer.".into(),
                back: "Uninstall and install it in Steam".into(),
                proof: format!("Steam lists it in {file}."),
                older: None,
                many: String::new(),
            });
        }
    }
    None
}

/// Puts in the folders of this computer. Nothing if one is not known.
fn expand(path: &str, vars: &HashMap<&'static str, String>) -> Option<String> {
    let mut out = String::new();
    for (i, part) in path.split('%').enumerate() {
        out += if i % 2 == 1 { vars.get(part)? } else { part };
    }
    Some(out)
}

/// The folders that fit a path in which `*` is any one folder.
fn matches(path: &str) -> Vec<PathBuf> {
    let mut parts = path.split("\\*\\");
    let mut all = vec![PathBuf::from(parts.next().unwrap_or_default())];
    for rest in parts {
        all = all.iter().filter_map(|dir| std::fs::read_dir(dir).ok()).flatten().flatten().map(|e| e.path().join(rest)).filter(|p| p.is_dir()).collect();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_says_how_it_knows_and_explains_itself() {
        for rule in Catalog::with(|_| None).rules {
            let proofs = rule.beside.len() + rule.inside.len() + rule.above.len();
            assert!(rule.path.is_empty() != rule.folder.is_empty(), "{}: a path or a folder", rule.name);
            assert!(rule.folder.is_empty() || proofs > 0, "{}: a name alone proves nothing", rule.name);
            assert!(rule.path.len() < 2 || !rule.many.is_empty() || rule.back.contains("itself"), "{}: several places need one line", rule.name);
            for text in [&rule.name, &rule.why, &rule.what, &rule.gone] {
                assert!(!text.is_empty(), "{}: a text is missing", rule.name);
            }
            assert!(rule.why.chars().count() <= 48, "{}: the short line is too long", rule.name);
        }
    }

    #[test]
    fn unknown_places_are_left_out() {
        let vars = HashMap::from([("APPDATA", "C:\\Me".to_string())]);
        assert_eq!(expand("%APPDATA%\\x", &vars).as_deref(), Some("C:\\Me\\x"));
        assert_eq!(expand("%LOCALAPPDATA%\\x", &vars), None);
    }
}
