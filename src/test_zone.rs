//! Runs a test as if this computer were in other time zones

use std::env;
use std::process::Command;

/// A program can't safely change its own time zone, so the test starts itself again in each one. There, this returns the
/// zone. In the test that started them, it returns nothing once all of them have passed. A zone has a name of three
/// letters, because Windows doesn't know others, and the hours from there to UTC.
pub fn each<'a>(test: &str, zones: &[&'a str]) -> Option<&'a str> {
    const ZONE: &str = "ZONE_OF_THE_TEST";
    if let Ok(this) = env::var(ZONE) {
        return zones.iter().copied().find(|zone| *zone == this);
    }
    for zone in zones {
        let ran = Command::new(env::current_exe().unwrap())
            .args([test, "--exact"])
            .envs([("TZ", zone), (ZONE, zone)])
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(said.contains("1 passed"), "{zone}: {said}");
    }
    None
}
