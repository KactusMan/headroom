//! Read-only: `cargo run --release --example report -- C`. Scans a drive and prints what it would suggest.

use headroom_core::{places::Places, scan::Progress, session::Session};

fn main() {
    let letter = std::env::args()
        .nth(1)
        .and_then(|a| a.chars().next())
        .unwrap_or('C')
        .to_ascii_uppercase();
    let mb = |b: u64| format!("{:>9.1} MB", b as f64 / 1048576.0);
    let start = std::time::Instant::now();
    let session =
        Session::scan(letter, Places::detect(), &Progress::default()).expect("scan failed");
    let report = session.report();
    println!(
        "{letter}: {} files in {:.1?}, {} folders unreadable",
        report.files,
        start.elapsed(),
        report.unreadable
    );
    println!("tracks opens: {}, bin: {:?}", report.tracked, report.bin);
    println!("{:#?}", report.breakdown);
    println!("\nSAFE TO CLEAR");
    for g in report.groups {
        println!(
            "{} {:>7} files  {} admin={} close={:?}",
            mb(g.size),
            g.count,
            g.title,
            g.needs_admin,
            g.close_first
        );
    }
    println!("\nREVIEW ({})", report.items.len());
    for i in report.items.iter().take(60) {
        println!(
            "{} {:?}/{:?} {}\n              {}",
            mb(i.size),
            i.kind,
            i.confidence,
            i.path.display(),
            i.reason
        );
    }
    println!("\nWINDOWS");
    for m in &report.managed {
        println!("{} {}", mb(m.size), m.title);
    }
    println!("\nAPPS ({})", report.apps.len());
    for a in report.apps.iter().take(25) {
        println!(
            "{} {} last={:?} support={}",
            mb(a.size),
            a.name,
            a.last_opened,
            a.support
        );
    }
}
