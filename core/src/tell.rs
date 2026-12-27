//! A report in words and in JSON, for an agent or a script.

use serde_json::{Value, json};

use crate::rules::Verdict;
use crate::scan::{Finding, Part, Report};
use crate::size;

/// What an agent needs to know about these findings. Short, since every word costs tokens.
pub fn text(findings: &[&Finding]) -> String {
    let mut out = String::from("Diskos looked at my drive and found this. Diskos deletes nothing. Ask me before you delete anything, and touch only the paths below.\n");
    for f in findings {
        let k = &f.known;
        let verdict = if f.can_go() { "can be made again" } else { "my decision, ask about this one by name" };
        out += &format!("\n{} ({}, {verdict})\n  If it goes: {}\n", k.name, size(f.size), k.gone);
        if !k.back.is_empty() {
            out += &format!("  To get it back: {}\n", k.back);
        }
        match (k.older, f.paths.first().and_then(|p| p.parent())) {
            // Temporary folders come in hundreds.
            (Some(days), Some(dir)) => out += &format!("  In {}: only folders in which nothing changed for {days} days ({} now)\n", dir.display(), f.paths.len()),
            _ => f.paths.iter().for_each(|p| out += &format!("  {}\n", p.display())),
        }
    }
    out
}

pub fn json(report: &Report) -> Value {
    let findings: Vec<Value> = report.findings.iter().map(|f| {
        let k = &f.known;
        json!({
            "name": k.name,
            "verdict": match k.verdict { Verdict::Again => "again", Verdict::Yours => "yours" },
            "bytes": f.size,
            "what": k.what,
            "if_it_goes": k.gone,
            "to_get_it_back": k.back,
            "proof": k.proof,
            "unchanged_for_days": k.older,
            "paths": f.paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        })
    }).collect();
    let part = |part| report.parts.iter().find(|p| p.0 == part).map_or(0, |p| p.1);
    json!({
        "total": report.space.total,
        "free": report.space.free,
        "can_go": report.can_go(),
        "rest": { "programs": part(Part::Programs), "files": part(Part::Files), "app_data": part(Part::Apps), "windows": part(Part::Windows) },
        "findings": findings,
    })
}
