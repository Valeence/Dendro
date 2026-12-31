//! How the Mac is doing, read with the tools of macOS. Nothing is installed on it.

use serde::Serialize;

use crate::{
    session::{self, Ssh},
    wake::Wake,
    Result,
};

const SCRIPT: &str = include_str!("mac/monitor.sh");

/// What could not be read is `None`, never a zero.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Metrics {
    pub os: String,
    pub name: String,
    #[serde(skip)]
    pub host: String,
    #[serde(skip)]
    pub wake: Option<Wake>,
    chip: String,
    cores: Option<u32>,
    uptime: Option<u64>,
    cpu: Option<f64>,
    ram: Option<u64>,
    used: Option<u64>,
    disk: Option<u64>,
    free: Option<u64>,
    battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Battery {
    level: u8,
    charging: bool,
}

impl Battery {
    /// `87%; discharging`
    fn parse(text: &str) -> Option<Self> {
        let (level, state) = text.split_once(';')?;
        let level = level.trim().strip_suffix('%')?.parse().ok()?;
        (level <= 100).then_some(Self {
            level,
            charging: matches!(state.trim(), "charging" | "charged" | "finishing charge"),
        })
    }
}

/// What the apps and the system hold, without the cache that macOS gives back on demand. All from
/// one `vm_stat`, so that the counters are of the same moment.
fn memory_used(text: &str, ram: u64) -> Option<u64> {
    let (_, rows) = text.rsplit_once("Mach Virtual Memory Statistics:")?;
    let (header, rows) = rows.split_once('\n')?;
    let page: u64 = header
        .trim()
        .strip_prefix("(page size of ")?
        .strip_suffix(" bytes)")?
        .parse()
        .ok()?;
    if !page.is_power_of_two() || !(4096..=65536).contains(&page) {
        return None;
    }
    let pages = |name: &str| -> Option<u64> {
        let (_, value) = rows
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.trim() == name)?;
        let count = value.trim().trim_end_matches('.').parse().ok()?;
        (count <= ram / page).then_some(count)
    };
    let used = pages("Anonymous pages")?.checked_sub(pages("Pages purgeable")?)?
        + pages("Pages wired down")?
        + pages("Pages occupied by compressor")?;
    (used <= ram / page).then_some(used * page)
}

fn parse(text: &str) -> Result<Metrics> {
    let get = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| *name == key)
            .map_or("", |(_, value)| value.trim())
    };
    let words = |key: &str| -> String {
        get(key)
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect()
    };
    let number = |key: &str| get(key).parse::<u64>().ok();
    let os = words("os");
    if os.is_empty() || !os.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("macos");
    }
    let ram = number("ram").filter(|ram| *ram > 0);
    let disk = number("disk").filter(|disk| *disk > 0);
    let host = format!("{}.local", get("host"));
    Ok(Metrics {
        os,
        name: words("name"),
        host: if crate::store::is_address(&host) {
            host
        } else {
            String::new()
        },
        wake: Wake::parse(get("wake")),
        chip: words("chip"),
        cores: get("cores").parse().ok(),
        uptime: number("uptime"),
        cpu: get("cpu")
            .parse()
            .ok()
            .filter(|cpu| (0.0..=100.0).contains(cpu)),
        used: ram.and_then(|ram| memory_used(text, ram)),
        ram,
        free: number("free").filter(|free| disk.is_some_and(|disk| *free <= disk)),
        disk,
        battery: Battery::parse(get("battery")),
    })
}

pub async fn read(ssh: &Ssh) -> Result<Metrics> {
    parse(&String::from_utf8_lossy(
        &session::script(ssh, SCRIPT).await?,
    ))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const SAID: &str = "os=26.1\nname=Mac de test\nhost=mac-de-test\nchip=Apple M4\ncores=10\n\
        ram=17179869184\nuptime=93784\nbattery=\t87%; discharging\n\
        wake=02:ab:00:00:01:2a 192.168.1.255\ncpu=12.40\ndisk=494384795648\nfree=212384795648\n\
        Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
        Pages free:                               10000.\n\
        Pages wired down:                        100000.\n\
        Pages purgeable:                           5000.\n\
        Anonymous pages:                         305000.\n\
        Pages occupied by compressor:             50000.\n";

    #[test]
    fn everything_is_read() {
        let metrics = parse(SAID).unwrap();
        assert_eq!(metrics.name, "Mac de test");
        assert_eq!(metrics.host, "mac-de-test.local");
        assert_eq!(metrics.wake.unwrap().card, [2, 0xab, 0, 0, 1, 0x2a]);
        assert_eq!(metrics.cpu, Some(12.4));
        assert_eq!(metrics.used, Some(450_000 * 16384));
        let battery = metrics.battery.unwrap();
        assert!(battery.level == 87 && !battery.charging);
    }

    #[test]
    fn what_is_missing_or_absurd_is_not_shown() {
        let metrics =
            parse("os=15.0\nram=x\ncpu=120\ndisk=10\nfree=20\nhost=a b\nname=\u{7}Mac").unwrap();
        assert_eq!(metrics.name, "Mac");
        assert_eq!(metrics.host, "");
        assert!(metrics.ram.is_none() && metrics.used.is_none() && metrics.cpu.is_none());
        assert!(metrics.disk == Some(10) && metrics.free.is_none());
        assert!(metrics.battery.is_none() && metrics.wake.is_none());
        assert_eq!(parse("os=Linux").err(), Some("macos"));
        assert_eq!(parse("").err(), Some("macos"));
    }

    #[test]
    fn memory_needs_every_counter() {
        let ram = 17_179_869_184;
        assert!(memory_used(SAID, ram).is_some());
        for (from, to) in [
            ("16384 bytes", "16385 bytes"),
            ("Pages wired down", "Pages"),
            ("305000.", "999999999."),
            ("5000.", "400000."),
        ] {
            assert_eq!(memory_used(&SAID.replace(from, to), ram), None, "{from}");
        }
    }

    #[test]
    fn a_battery_is_charging_or_not() {
        let charging = |text| Battery::parse(text).map(|battery| battery.charging);
        assert_eq!(charging(" 100%; charged"), Some(true));
        assert_eq!(charging("5%; AC attached"), Some(false));
        assert_eq!(charging("101%; charging"), None);
        assert_eq!(charging(""), None);
    }

    /// The script only reads, so it can run where the tests do.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_script_works_on_macos() {
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", SCRIPT])
            .env("SSH_CONNECTION", "")
            .output()
            .unwrap();
        assert!(output.status.success());
        let metrics = parse(&String::from_utf8_lossy(&output.stdout)).unwrap();
        assert!(metrics.cpu.is_some() && metrics.used.is_some());
        assert!(metrics.free.is_some() && metrics.uptime.is_some());
    }
}
