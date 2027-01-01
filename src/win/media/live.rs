//! Opt-in Windows session test. See tests/fixtures for the two muted players.
use super::*;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command as Process};

struct Fixture(Child);

impl Fixture {
    fn start(name: &str) -> Self {
        let exe = Path::new("target/bench/sources").join(format!("{name}.exe"));
        Self(Process::new(exe).creation_flags(0x08000000).spawn().expect("build the test players first"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(test: impl Fn() -> bool, reason: &str) {
    let start = Instant::now();
    while !test() {
        assert!(start.elapsed() < Duration::from_secs(10), "{reason}");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
#[ignore = "requires Windows desktop and the two local muted test players"]
fn live_sources() {
    let alpha = Fixture::start("Alpha");
    let beta = Fixture::start("Beta");
    thread::sleep(Duration::from_secs(3));
    let settings = Settings { sync_interval_ms: 150, ..Settings::defaults(false) };
    let watcher = PlaybackWatcher::spawn(HWND::default(), 0x8002, settings);
    let id = |name: &str| watcher.latest().sources.into_iter().find(|s| s.app == name).map(|s| s.id);
    let a = "TaskplayFixture.Alpha";
    let b = "TaskplayFixture.Beta";
    wait_for(|| id(a).is_some() && id(b).is_some(), "both sources should appear");
    let (first, second) = (id(a), id(b));
    wait_for(
        || watcher.latest().sources.iter().any(|s| Some(s.id) == second && s.title.contains("Beta Track 0")),
        "missing track title or unstable session ID",
    );
    let state = |name: &str| {
        std::fs::read_to_string(format!("target/bench/sources/{name}.status")).unwrap_or_default()
    };
    watcher.select(first);
    wait_for(|| watcher.latest().selected == first, "select Alpha");
    let start = Instant::now();
    watcher.select(second);
    wait_for(|| watcher.latest().selected == second, "select Beta");
    println!("Selected Beta in {:?}", start.elapsed());
    thread::sleep(Duration::from_millis(600));
    assert_eq!(id(b), second);
    assert!(!watcher.latest().playing);
    assert_eq!(state("Alpha"), "Playing 0");
    assert_eq!(state("Beta"), "Paused 0");
    watcher.control(Button::PlayPause, second);
    wait_for(|| state("Beta") == "Playing 0", "targeted play");
    watcher.control(Button::Next, second);
    wait_for(|| state("Beta") == "Playing 1", "targeted skip");
    wait_for(
        || watcher.latest().sources.iter().any(|s| Some(s.id) == second && s.title.contains("Beta Track 1")),
        "updated track title",
    );
    watcher.control(Button::Previous, second);
    wait_for(|| state("Beta") == "Playing 0", "targeted previous");
    watcher.control(Button::PlayPause, second);
    wait_for(|| state("Beta") == "Paused 0", "targeted pause");
    assert_eq!(state("Alpha"), "Playing 0");
    watcher.select(first);
    wait_for(|| watcher.latest().selected == first && watcher.latest().playing, "reselect Alpha");
    watcher.configure(Settings { handoff: true, ..settings });
    watcher.select(second);
    wait_for(|| state("Alpha") == "Paused 0" && state("Beta") == "Playing 0", "transfer from Alpha to Beta");
    watcher.configure(settings);
    watcher.select(None);
    wait_for(|| watcher.latest().selected.is_none(), "automatic");
    watcher.configure(Settings { show_metadata: false, ..settings });
    wait_for(
        || watcher.latest().sources.iter().any(|s| Some(s.id) == second && s.app == b && s.title.is_empty()),
        "hide titles",
    );
    watcher.cycle();
    wait_for(|| watcher.latest().selected.is_some(), "cycle from automatic");
    watcher.select(second);
    wait_for(|| watcher.latest().selected == second, "pin Beta before closure");
    drop(alpha);
    wait_for(|| id(a).is_none(), "Alpha should disappear");
    assert_eq!(watcher.latest().selected, second, "Beta stays pinned when another player closes");
    drop(beta);
    wait_for(|| id(b).is_none() && watcher.latest().selected.is_none(), "return to automatic on removal");
    watcher.stop();
}
