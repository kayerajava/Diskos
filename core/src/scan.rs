//! Walks over a drive with all cores and adds up what is there.

use std::collections::HashMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

use crate::drive::{Space, space};
use crate::rules::{Catalog, Known, Verdict, key};

/// Smaller things are not worth a line.
const LEAST: u64 = 50 << 20;
/// A folder that nothing explains gets a line from this size on.
const BIG: u64 = 5 << 30;

/// What the rest of a drive is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Programs,
    Files,
    Apps,
    Windows,
}

/// One line of advice.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub known: Known,
    pub paths: Vec<PathBuf>,
    pub size: u64,
    pub newest: Option<SystemTime>,
}

impl Finding {
    pub fn can_go(&self) -> bool {
        self.known.verdict == Verdict::Again
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub space: Space,
    pub files: u64,
    pub took: Duration,
    /// The biggest first, what can go before what only the user can decide.
    pub findings: Vec<Finding>,
    pub parts: Vec<(Part, u64)>,
}

impl Report {
    pub fn can_go(&self) -> u64 {
        self.findings.iter().filter(|f| f.can_go()).map(|f| f.size).sum()
    }
}

/// How far a scan is, for others to look at and to stop it.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    size: u64,
    newest: Option<SystemTime>,
}

impl Sum {
    fn and(self, other: Self) -> Self {
        Self { size: self.size + other.size, newest: self.newest.max(other.newest) }
    }
}

struct Walk<'a> {
    catalog: &'a Catalog,
    progress: &'a Progress,
    parts: HashMap<String, Part>,
    /// Folders that hold everything of a user. They are never one line.
    broad: Vec<String>,
    sums: [AtomicU64; 4],
    found: Mutex<Vec<Finding>>,
    now: SystemTime,
}

#[cfg(windows)]
fn on_disk(data: &Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    // Files that are only in the cloud show their size, but take up nothing here.
    const ELSEWHERE: u32 = 0x1000 | 0x40_0000;
    if data.file_attributes() & ELSEWHERE != 0 { 0 } else { data.len() }
}

#[cfg(not(windows))]
fn on_disk(data: &Metadata) -> u64 {
    data.len()
}

impl Walk<'_> {
    /// The files of a folder together, and the folders in it. Links are not followed.
    // ponytail: hard links count every time, so C:\Windows looks bigger. Open each file for its id if that matters.
    fn list(&self, dir: &Path) -> (Sum, Vec<PathBuf>) {
        let (mut sum, mut dirs, mut files) = (Sum::default(), Vec::new(), 0);
        if self.progress.stop.load(Relaxed) {
            return (sum, dirs);
        }
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if let Ok(data) = entry.metadata() {
                files += 1;
                sum = sum.and(Sum { size: on_disk(&data), newest: data.modified().ok().max(data.created().ok()) });
            }
        }
        self.progress.files.fetch_add(files, Relaxed);
        self.progress.bytes.fetch_add(sum.size, Relaxed);
        (sum, dirs)
    }

    /// Adds up everything in a folder.
    fn measure(&self, dir: &Path) -> Sum {
        let (sum, dirs) = self.list(dir);
        dirs.par_iter().map(|d| self.measure(d)).reduce(Sum::default, Sum::and).and(sum)
    }

    fn count(&self, part: Part, size: u64) {
        self.sums[part as usize].fetch_add(size, Relaxed);
    }

    fn add(&self, known: Known, paths: Vec<PathBuf>, sum: Sum) {
        self.found.lock().unwrap().push(Finding { known, paths, size: sum.size, newest: sum.newest });
    }

    /// Goes through a folder and gives back the size of what no finding covers.
    fn walk(&self, dir: &Path, part: Part) -> Sum {
        let (files, dirs) = self.list(dir);
        self.count(part, files.size);
        let rest: Vec<Sum> = dirs.par_iter().map(|d| self.enter(d, part)).collect();
        let biggest = rest.iter().map(|s| s.size).max().unwrap_or(0);
        let all = rest.into_iter().fold(files, Sum::and);
        // The folder where most of it comes together, not each one above it.
        let gathers = all.size >= BIG && biggest < all.size / 5 * 3;
        if gathers && matches!(part, Part::Files | Part::Apps) && !self.broad.contains(&key(dir)) {
            self.add(unknown(dir), vec![dir.into()], all);
            return Sum::default();
        }
        all
    }

    fn enter(&self, dir: &Path, part: Part) -> Sum {
        let part = self.parts.get(&key(dir)).copied().unwrap_or(part);
        // What Windows needs is never a suggestion.
        let known = if part == Part::Windows { None } else { self.catalog.know(dir) };
        let Some(known) = known else { return self.walk(dir, part) };
        if let Some(days) = known.older {
            let (files, dirs) = self.list(dir);
            self.count(part, files.size);
            let limit = self.now - Duration::from_secs(days * 86400);
            let all: Vec<(PathBuf, Sum)> = dirs.into_par_iter().map(|d| { let sum = self.measure(&d); (d, sum) }).collect();
            let (old, new): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, s)| s.newest.is_some_and(|t| t < limit));
            self.count(part, new.iter().map(|(_, s)| s.size).sum());
            let sum = old.iter().fold(Sum::default(), |a, (_, s)| a.and(*s));
            self.add(known, old.into_iter().map(|(d, _)| d).collect(), sum);
            return Sum::default();
        }
        let sum = self.measure(dir);
        if known.verdict == Verdict::Yours {
            self.count(part, sum.size);
        }
        self.add(known, vec![dir.into()], sum);
        Sum::default()
    }
}

fn unknown(dir: &Path) -> Known {
    Known {
        name: dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy().into_owned(),
        verdict: Verdict::Yours,
        why: "Diskos does not know this folder".into(),
        what: "It is big, but no rule can prove what it is. Open it and look.".into(),
        gone: "Diskos cannot tell.".into(),
        back: String::new(),
        proof: "None.".into(),
        older: None,
        many: String::new(),
    }
}

/// Reads a drive or a folder. It changes nothing.
pub fn scan(root: &Path, catalog: &Catalog, progress: &Progress) -> Report {
    let start = std::time::Instant::now();
    let var = |name: &str| catalog.var(name).map(PathBuf::from);
    let mut parts = HashMap::new();
    let mut put = |path: Option<PathBuf>, part| path.map(|p| parts.insert(key(&p), part));
    for name in ["Program Files", "Program Files (x86)", "XboxGames", "Games", "SteamLibrary"] {
        put(Some(root.join(name)), Part::Programs);
    }
    put(var("LOCALAPPDATA").map(|p| p.join("Programs")), Part::Programs);
    for path in [var("PROGRAMDATA"), var("USERPROFILE").map(|p| p.join("AppData"))] {
        put(path, Part::Apps);
    }
    for name in ["System Volume Information", "Recovery", "$WinREAgent"] {
        put(Some(root.join(name)), Part::Windows);
    }
    put(var("SYSTEMROOT"), Part::Windows);
    // Windows keeps its own things here, apart from the crash reports.
    let own = var("PROGRAMDATA").map(|p| p.join("Microsoft"));
    put(own.as_ref().map(|p| p.join("Windows").join("WER")), Part::Apps);
    put(own, Part::Windows);
    let home = var("USERPROFILE");
    let broad = [Some(root.into()), home.as_ref().and_then(|h| h.parent()).map(Path::to_path_buf), home.clone(), home.as_ref().map(|h| h.join("AppData")), home.as_ref().map(|h| h.join("Desktop")),
        home.as_ref().map(|h| h.join("Documents")), var("LOCALAPPDATA"), var("APPDATA"), var("PROGRAMDATA")];
    let walk = Walk {
        catalog,
        progress,
        parts,
        broad: broad.iter().flatten().map(|p| key(p)).collect(),
        sums: Default::default(),
        found: Mutex::default(),
        now: SystemTime::now(),
    };
    walk.walk(root, Part::Files);
    let findings = tidy(walk.found.into_inner().unwrap());
    let mut parts: Vec<_> = [Part::Programs, Part::Files, Part::Apps, Part::Windows].into_iter().zip(walk.sums.map(|s| s.into_inner())).collect();
    let space = space(root).unwrap_or_default();
    // Windows keeps files that nobody may read, and links that count twice. What is left of the used space is its part.
    let others: u64 = parts[..3].iter().map(|p| p.1).sum::<u64>() + findings.iter().filter(|f| f.can_go()).map(|f| f.size).sum::<u64>();
    if space.total > 0 {
        parts[3].1 = (space.total - space.free).saturating_sub(others);
    }
    Report { space, files: progress.files.load(Relaxed), took: start.elapsed(), findings, parts }
}

/// Puts findings of one kind on one line, leaves out the small ones and sorts them.
fn tidy(found: Vec<Finding>) -> Vec<Finding> {
    let mut all: Vec<Finding> = Vec::new();
    let mut lines: HashMap<String, usize> = HashMap::new();
    for one in found {
        if !one.known.many.is_empty() {
            if let Some(i) = lines.get(&one.known.many) {
                let line = &mut all[*i];
                line.size += one.size;
                line.newest = line.newest.max(one.newest);
                line.paths.extend(one.paths);
                continue;
            }
            lines.insert(one.known.many.clone(), all.len());
        }
        all.push(one);
    }
    all.retain(|f| f.size >= LEAST);
    for line in all.iter_mut().filter(|f| f.paths.len() > 1 && !f.known.many.is_empty()) {
        line.known.name = line.known.many.replace("{n}", &line.paths.len().to_string());
        line.known.proof = format!("Each of the {} was checked. {}", line.paths.len(), line.known.proof);
        line.paths.sort();
    }
    all.sort_by_cached_key(|f| (!f.can_go(), std::cmp::Reverse(f.size), f.known.name.clone()));
    all
}

/// What is directly in a folder, the biggest first, with how big it is and when it last changed.
pub fn folder(path: &Path, catalog: &Catalog) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    let progress = Progress::default();
    let walk = Walk { catalog, progress: &progress, parts: HashMap::new(), broad: Vec::new(), sums: Default::default(), found: Mutex::default(), now: SystemTime::now() };
    let entries: Vec<_> = std::fs::read_dir(path).into_iter().flatten().flatten().collect();
    let mut all: Vec<_> = entries.par_iter().filter_map(|e| {
        let data = e.metadata().ok().filter(|d| !d.is_symlink())?;
        let sum = if data.is_dir() { walk.measure(&e.path()) } else { Sum { size: on_disk(&data), newest: data.modified().ok() } };
        Some((e.path(), sum.size, sum.newest))
    }).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.1));
    all
}

/// Looks again at one path of a finding: is it still there, and can it still go?
pub fn still(known: &Known, path: &Path, catalog: &Catalog) -> bool {
    if !std::fs::symlink_metadata(path).is_ok_and(|d| d.is_dir()) {
        return false;
    }
    let again = |k: Option<Known>, older| k.is_some_and(|k| k.verdict == Verdict::Again && k.older == older);
    let Some(days) = known.older else { return again(catalog.know(path), None) };
    let progress = Progress::default();
    let now = SystemTime::now();
    let walk = Walk { catalog, progress: &progress, parts: HashMap::new(), broad: Vec::new(), sums: Default::default(), found: Mutex::default(), now };
    again(path.parent().and_then(|p| catalog.know(p)), Some(days)) && walk.measure(path).newest.is_some_and(|t| t < now - Duration::from_secs(days * 86400))
}
