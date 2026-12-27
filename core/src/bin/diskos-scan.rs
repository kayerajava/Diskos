//! Diskos without a window, for agents and scripts. It only reads.

use std::path::Path;

use diskos_core::*;

const HELP: &str = "diskos-scan [folder] [--json]

Looks at a drive or a folder, by default at C:\\, and tells what can go and why.
It only reads. It has no way to delete anything.";

fn main() {
    let (mut root, mut as_json) = (if cfg!(windows) { "C:\\".to_string() } else { "/".to_string() }, false);
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => return println!("{HELP}"),
            other if other.starts_with('-') => {
                eprintln!("Unknown option {other}\n\n{HELP}");
                std::process::exit(2);
            }
            other => root = other.into(),
        }
    }
    // `C:` alone means the folder that is open on that drive.
    if root.ends_with(':') {
        root.push('\\');
    }
    if !Path::new(&root).is_dir() {
        eprintln!("There is no folder {root}");
        std::process::exit(1);
    }
    let report = scan(Path::new(&root), &Catalog::new(), &Progress::default());
    if as_json {
        println!("{:#}", json(&report));
    } else {
        println!("{} can go. {} of {} are free.\n", size(report.can_go()), size(report.space.free), size(report.space.total));
        print!("{}", text(&report.findings.iter().collect::<Vec<_>>()));
    }
}
