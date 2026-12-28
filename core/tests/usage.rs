use std::path::PathBuf;

use headroom_core::usage::{Evidence, Times, judge, link_target};

const DAY: i64 = 86_400;
const NOW: i64 = 1_800_000_000;

fn times(created: i64, modified: i64, accessed: i64) -> Times {
    let ago = |d: i64| NOW - d * DAY;
    Times {
        created: ago(created),
        modified: ago(modified),
        accessed: ago(accessed),
    }
}

#[test]
fn a_year_old_video_nobody_opened() {
    let u = judge(times(365, 365, 365), None, true, NOW);
    assert_eq!((u.evidence, u.idle_days), (Evidence::NeverOpened, 365));
}

#[test]
fn copying_an_old_file_counts_from_when_it_arrived() {
    // Modified three years ago, but only copied here last week.
    let u = judge(times(7, 1000, 7), None, true, NOW);
    assert_eq!(u.idle_days, 7);
}

#[test]
fn a_recent_read_counts_as_use_but_not_as_you() {
    let u = judge(times(365, 365, 3), None, true, NOW);
    assert_eq!((u.evidence, u.idle_days), (Evidence::Read, 3));
}

#[test]
fn recent_items_prove_a_person_opened_it() {
    let u = judge(times(365, 365, 40), Some(NOW - 40 * DAY), true, NOW);
    assert_eq!((u.evidence, u.idle_days), (Evidence::OpenedByYou, 40));
}

#[test]
fn a_later_background_read_is_not_credited_to_you() {
    let u = judge(times(365, 365, 2), Some(NOW - 200 * DAY), true, NOW);
    assert_eq!((u.evidence, u.idle_days), (Evidence::Read, 2));
}

#[test]
fn never_claims_unopened_when_windows_is_not_recording() {
    let u = judge(times(365, 365, 365), None, false, NOW);
    assert_eq!((u.evidence, u.read), (Evidence::ChangesOnly, None));
}

#[test]
fn a_clock_set_in_the_future_is_not_negative_idle_time() {
    assert_eq!(judge(times(-10, -10, -10), None, true, NOW).idle_days, 0);
}

fn shortcut(path: &str) -> Vec<u8> {
    let mut d = vec![0u8; 0x4C];
    d[0] = 0x4C;
    d[20] = 0b10; // LinkInfo present, no ID list
    let base = 0x1C + 4;
    let total = base + path.len() + 2;
    for n in [total, 0x1C, 1, 0x1C, base, 0, base + path.len() + 1, 0] {
        d.extend((n as u32).to_le_bytes());
    }
    d.extend(path.as_bytes());
    d.extend([0, 0]);
    d
}

#[test]
fn reads_shortcut_targets() {
    assert_eq!(
        link_target(&shortcut(r"C:\v\a.mp4")),
        Some(PathBuf::from(r"C:\v\a.mp4"))
    );
}

#[test]
fn damaged_shortcuts_never_panic() {
    let good = shortcut(r"C:\v\a.mp4");
    for cut in 0..good.len() {
        let _ = link_target(&good[..cut]);
    }
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] = 0xFF;
        let _ = link_target(&bad);
    }
}
