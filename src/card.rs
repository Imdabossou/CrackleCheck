//! Finds USB sound cards and reads what the kernel says about them.

use std::fs;
use std::path::Path;

pub struct Card {
    pub number: u32,
    pub id: String,
    pub name: String,
    pub port: String,
    pub controller: String,
}

/// One way of playing to the card (an "altset"), from /proc/asound/cardN/streamN.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Altset {
    interface: String,
    altset: String,
    pub sync: String,
    /// Time between packets. The kernel leaves it out at full speed, where it's always 1 ms.
    pub interval_us: Option<f64>,
    /// Whether the card reports its pace on an endpoint of its own.
    pub explicit_feedback: bool,
}

/// Every connected USB sound card that can play, in card order.
pub fn all() -> Vec<Card> {
    let mut cards: Vec<Card> = fs::read_dir("/proc/asound")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix("card")?.parse().ok())
        .filter_map(read)
        .collect();
    cards.sort_by_key(|c| c.number);
    cards
}

/// Reads one card, or `None` if it isn't a USB one or only records, like a webcam.
fn read(number: u32) -> Option<Card> {
    let dir = format!("/proc/asound/card{number}");
    // Only the USB audio driver creates this file.
    if !Path::new(&dir).join("usbid").exists() || !plays(&names(&dir)) {
        return None;
    }
    let id = fs::read_to_string(format!("{dir}/id")).ok()?.trim().to_string();
    let list = fs::read_to_string("/proc/asound/cards").unwrap_or_default();
    let interface = fs::canonicalize(format!("/sys/class/sound/card{number}/device")).ok();
    let (port, controller) =
        interface.and_then(|p| location(p.to_str()?)).unwrap_or_else(|| ("unknown".into(), "unknown".into()));
    Some(Card { number, name: name_in(&list, number).unwrap_or_else(|| id.clone()), id, port, controller })
}

/// The names in a folder, sorted.
fn names(dir: &str) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    v.sort();
    v
}

/// Whether a card's folder has a playback device, such as pcm0p.
fn plays(names: &[String]) -> bool {
    names.iter().any(|n| n.starts_with("pcm") && n.ends_with('p'))
}

/// The card's name from the text of /proc/asound/cards.
fn name_in(list: &str, number: u32) -> Option<String> {
    list.lines().find_map(|l| {
        let (n, rest) = l.trim_start().split_once(' ')?;
        (n.parse() == Ok(number)).then_some(())?;
        Some(rest.split_once("]:")?.1.split_once(" - ")?.1.trim().to_string())
    })
}

/// USB port and controller, from the sysfs path of the card's USB interface.
fn location(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.split('/').collect();
    let root = parts.iter().position(|p| p.strip_prefix("usb").is_some_and(|n| n.parse::<u32>().is_ok()))?;
    let port = parts.last()?.split(':').next()?;
    Some((port.to_string(), parts.get(root.checked_sub(1)?)?.to_string()))
}

/// The altset now playing, from the text of a stream file.
pub fn running_altset(text: &str) -> Option<Altset> {
    let playback = text.split("\nCapture:").next()?.split_once("Playback:")?.1;
    let (mut interface, mut altset) = (None, None);
    let mut all: Vec<Altset> = Vec::new();
    let mut current = String::new();
    for line in playback.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("Interface = ") {
            interface = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("Altset = ") {
            altset = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("Interface ") {
            current = v.to_string();
        } else if let Some(v) = line.strip_prefix("Altset ") {
            all.push(Altset { interface: current.clone(), altset: v.to_string(), ..Default::default() });
        } else if let Some(a) = all.last_mut() {
            if line.starts_with("Endpoint: ") {
                a.sync = line.rsplit_once('(').map_or("", |x| x.1).trim_end_matches(')').to_string();
            } else if let Some(v) = line.strip_prefix("Data packet interval: ") {
                a.interval_us = v.trim_end_matches(" us").parse().ok();
            } else if line == "Implicit Feedback Mode: No" {
                // Only printed if there is a feedback endpoint at all.
                a.explicit_feedback = true;
            }
        }
    }
    let (interface, altset) = (interface?, altset?);
    all.into_iter().find(|a| a.interface == interface && a.altset == altset)
}

/// The playback device now running on a card, as (device, subdevice).
pub fn running_pcm(card: u32) -> Option<(u32, u32)> {
    let dir = format!("/proc/asound/card{card}");
    for pcm in names(&dir) {
        let Some(device) = pcm.strip_prefix("pcm").and_then(|p| p.strip_suffix('p')?.parse().ok()) else { continue };
        for sub in names(&format!("{dir}/{pcm}")) {
            let Some(n) = sub.strip_prefix("sub").and_then(|s| s.parse().ok()) else { continue };
            let status = fs::read_to_string(format!("{dir}/{pcm}/{sub}/status")).unwrap_or_default();
            if field(&status, "state") == Some("RUNNING") {
                return Some((device, n));
            }
        }
    }
    None
}

/// The value of a "name : value" line.
pub fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == name).then(|| v.trim())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = "\
Example Audio at usb-0000:0e:00.4-2, high speed : USB Audio

Playback:
  Status: Running
    Interface = 1
    Altset = 2
    Packet Size = 156
    Momentary freq = 48000 Hz (0x6.0000)
  Interface 1
    Altset 1
    Format: S16_LE
    Channels: 2
    Endpoint: 0x01 (1 OUT) (ADAPTIVE)
    Rates: 48000
    Data packet interval: 1000 us
  Interface 1
    Altset 2
    Format: S24_3LE
    Channels: 6
    Endpoint: 0x01 (1 OUT) (ASYNC)
    Rates: 48000, 96000
    Data packet interval: 125 us
    Sync Endpoint: 0x81 (1 IN)
    Implicit Feedback Mode: No

Capture:
  Status: Stop
  Interface 2
    Altset 1
    Endpoint: 0x82 (2 IN) (SYNC)
    Data packet interval: 500 us
";

    #[test]
    fn finds_the_running_altset() {
        let a = running_altset(STREAM).unwrap();
        assert_eq!((a.sync.as_str(), a.interval_us, a.explicit_feedback), ("ASYNC", Some(125.0), true));
        let first = running_altset(&STREAM.replace("Altset = 2", "Altset = 1")).unwrap();
        assert_eq!(
            (first.sync.as_str(), first.interval_us, first.explicit_feedback),
            ("ADAPTIVE", Some(1000.0), false)
        );
    }

    #[test]
    fn full_speed_cards_have_no_interval() {
        let text = STREAM.replace("    Data packet interval: 125 us\n", "").replace("high speed", "full speed");
        assert_eq!(running_altset(&text).unwrap().interval_us, None);
        assert!(running_altset(&text).unwrap().explicit_feedback);
    }

    #[test]
    fn implicit_feedback_is_not_explicit() {
        let text = STREAM.replace("Mode: No", "Mode: Yes");
        assert!(!running_altset(&text).unwrap().explicit_feedback);
    }

    #[test]
    fn ignores_capture_and_stopped_playback() {
        let stopped = STREAM.replace("    Interface = 1\n    Altset = 2\n", "");
        assert_eq!(running_altset(&stopped), None);
        assert_eq!(running_altset("x\n\nCapture:\n  Status: Running\n    Interface = 2\n    Altset = 1\n"), None);
    }

    #[test]
    fn a_webcam_does_not_play() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!plays(&names(&["id", "pcm0c", "stream0", "usbid"])));
        assert!(plays(&names(&["id", "pcm0c", "pcm0p", "stream0", "usbid"])));
    }

    #[test]
    fn reads_the_port_and_controller() {
        let l = |p| location(p).unwrap();
        assert_eq!(
            l("/sys/devices/pci0000:00/0000:00:08.1/0000:0e:00.4/usb3/3-2/3-2:1.0"),
            ("3-2".into(), "0000:0e:00.4".into())
        );
        assert_eq!(l("/sys/devices/pci0000:00/0000:02:00.0/usb1/1-4/1-4.3/1-4.3:1.0").0, "1-4.3");
        assert_eq!(location("/sys/devices/pci0000:00/sound"), None);
    }

    #[test]
    fn reads_names_and_fields() {
        let list = " 0 [HDMI           ]: HDA-Intel - HDA ATI HDMI\n                      HDA ATI at 0x1\n 1 [X4             ]: USB-Audio - Sound Blaster X4\n";
        assert_eq!(name_in(list, 1).unwrap(), "Sound Blaster X4");
        assert_eq!(field("state: RUNNING\nhw_ptr      : 123\n", "hw_ptr"), Some("123"));
    }
}
