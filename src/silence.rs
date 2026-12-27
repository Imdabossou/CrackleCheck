//! Plays silence to a card through PipeWire, so there is something to measure.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

pub struct Silence {
    player: Child,
    file: PathBuf,
}

impl Silence {
    /// Starts playing at least `seconds` of silence to the card.
    pub fn play(card: u32, seconds: u32) -> Result<Self, String> {
        let dump = Command::new("pw-dump").output().map_err(|e| format!("couldn't run pw-dump: {e}"))?;
        let node = sink(&String::from_utf8_lossy(&dump.stdout), card)
            .ok_or("PipeWire has no output for this card. Choose one of its output profiles in your sound settings")?;
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let file = dir.join(format!("cracklecheck-{}.wav", std::process::id()));
        write_wav(&file, seconds).map_err(|e| format!("couldn't write {}: {e}", file.display()))?;
        let player = Command::new("pw-play")
            .args(["--target", &node])
            .arg(&file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match player {
            Ok(player) => Ok(Self { player, file }),
            Err(e) => {
                let _ = fs::remove_file(&file);
                Err(format!("couldn't run pw-play: {e}"))
            }
        }
    }

    /// Deletes the file. Once the player has it open it no longer needs the name,
    /// and this way nothing is left behind if we are interrupted.
    pub fn unlink(&self) {
        let _ = fs::remove_file(&self.file);
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        let _ = self.player.kill();
        let _ = self.player.wait();
        self.unlink();
    }
}

/// The name of the card's preferred output, from what pw-dump prints.
fn sink(dump: &str, card: u32) -> Option<String> {
    let objects: serde_json::Value = serde_json::from_str(dump).ok()?;
    // Some versions write these numbers as text.
    let number = |v: &serde_json::Value| v.as_i64().or_else(|| v.as_str()?.parse().ok());
    objects
        .as_array()?
        .iter()
        .map(|o| &o["info"]["props"])
        .filter(|p| p["media.class"] == "Audio/Sink")
        .filter(|p| number(&p["api.alsa.pcm.card"]).or_else(|| number(&p["alsa.card"])) == Some(card.into()))
        .max_by_key(|p| number(&p["priority.session"]).unwrap_or(0))
        .and_then(|p| Some(p["node.name"].as_str()?.to_string()))
}

/// Writes a stereo 16-bit 48 kHz WAV file of silence.
fn write_wav(path: &PathBuf, seconds: u32) -> std::io::Result<()> {
    let data = seconds * 48000 * 4;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF");
    h.extend((36 + data).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(48000u32.to_le_bytes());
    h.extend(192000u32.to_le_bytes());
    h.extend(4u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend(b"data");
    h.extend(data.to_le_bytes());
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(&h)?;
    f.set_len(44 + u64::from(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_cards_preferred_output() {
        let dump = r#"[
            {"info": null},
            {"info": {"props": {"media.class": "Audio/Sink", "alsa.card": 1, "node.name": "other", "priority.session": 9000}}},
            {"info": {"props": {"media.class": "Audio/Sink", "alsa.card": 2, "node.name": "spdif", "priority.session": 600}}},
            {"info": {"props": {"media.class": "Audio/Sink", "api.alsa.pcm.card": "2", "node.name": "speakers", "priority.session": "1000"}}},
            {"info": {"props": {"media.class": "Audio/Source", "alsa.card": 3, "node.name": "mic"}}}]"#;
        assert_eq!(sink(dump, 2).unwrap(), "speakers");
        assert_eq!(sink(dump, 3), None);
        assert_eq!(sink("", 2), None);
    }
}
