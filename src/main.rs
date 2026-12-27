//! CrackleCheck estimates how many audio packets a USB sound card is losing.

mod card;
mod measure;
mod silence;

use card::Card;
use measure::Verdict;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

const HELP: &str = "\
Estimates how many audio packets a USB sound card is losing.

Usage: cracklecheck [options] [note]

  -c, --card CARD      card number or id (see --list), if there is more than one
  -s, --seconds N      how long to measure, 15 to 600 (default 30)
  -l, --list           list USB sound cards
      --log            show earlier results
  -h, --help           show this help
  -V, --version        show the version

It plays silence, so you won't hear anything. The note is saved with the
result, for example: cracklecheck new cable";

#[derive(Debug, PartialEq)]
enum Action {
    Help,
    Version,
    List,
    Log,
    Check { card: Option<String>, seconds: u32, note: String },
}

fn parse(args: impl Iterator<Item = String>) -> Result<Action, String> {
    let (mut card, mut seconds, mut note) = (None, 30, Vec::new());
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(Action::Help),
            "-V" | "--version" => return Ok(Action::Version),
            "-l" | "--list" => return Ok(Action::List),
            "--log" => return Ok(Action::Log),
            "-c" | "--card" => card = Some(args.next().ok_or("--card needs a card number or id")?),
            "-s" | "--seconds" => {
                seconds = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|s| (15..=600).contains(s))
                    .ok_or("--seconds needs a number from 15 to 600")?;
            }
            "--" => note.extend(args.by_ref()),
            o if o.starts_with('-') => return Err(format!("unknown option {o} (see --help)")),
            _ => note.push(a),
        }
    }
    Ok(Action::Check { card, seconds, note: note.join(" ") })
}

fn main() -> ExitCode {
    let result = parse(std::env::args().skip(1)).and_then(|action| match action {
        Action::Help => {
            say(HELP);
            Ok(())
        }
        Action::Version => {
            say(concat!("cracklecheck ", env!("CARGO_PKG_VERSION")));
            Ok(())
        }
        Action::List => {
            list();
            Ok(())
        }
        Action::Log => show_log(),
        Action::Check { card, seconds, note } => check(card.as_deref(), seconds, &note),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cracklecheck: {e}");
            ExitCode::FAILURE
        }
    }
}

fn list() {
    let cards = card::all();
    if cards.is_empty() {
        say("No USB sound cards found.");
    }
    for c in cards {
        say(&format!("{}  {}  {}  (port {}, controller {})", c.number, c.id, c.name, c.port, c.controller));
    }
}

/// The card asked for, or the only one there is.
fn choose(wanted: Option<&str>) -> Result<Card, String> {
    let mut cards = card::all();
    match wanted {
        Some(w) => cards
            .into_iter()
            .find(|c| c.id == w || c.number.to_string() == w)
            .ok_or_else(|| format!("no USB sound card called {w} (see --list)")),
        None if cards.len() > 1 => {
            list();
            Err(format!("there is more than one USB sound card, so choose one, for example: --card {}", cards[0].id))
        }
        None => cards.pop().ok_or_else(|| "no USB sound card found".into()),
    }
}

fn check(wanted: Option<&str>, seconds: u32, note: &str) -> Result<(), String> {
    let card = choose(wanted)?;
    println!("{}\nPort {}, controller {}", card.name, card.port, card.controller);

    let silence = silence::Silence::play(card.number, seconds + 10);
    let running = wait_until_running(card.number);
    if let Ok(s) = &silence {
        s.unlink();
    }
    let Some((device, sub)) = running else {
        return Err(match silence {
            Err(e) => format!("{e}.\nOr play something through the card yourself and run this again"),
            Ok(_) => "the card didn't start playing".into(),
        });
    };

    let dir = format!("/proc/asound/card{}", card.number);
    let read = |p: String| fs::read_to_string(&p).map_err(|e| format!("couldn't read {p}: {e}"));
    let altset = card::running_altset(&read(format!("{dir}/stream{device}"))?)
        .ok_or("couldn't tell how the card is being played to")?;
    if altset.sync != "ASYNC" || !altset.explicit_feedback {
        return Err("this test doesn't work with this card.\n\
             It needs one that sets its own pace and reports it separately (asynchronous,\n\
             with explicit feedback). Lost packets wouldn't show on this one"
            .into());
    }
    let interval = altset.interval_us.unwrap_or(1000.0);
    let pcm = format!("{dir}/pcm{device}p/sub{sub}");
    let rate = rate(&read(format!("{pcm}/hw_params"))?).ok_or("couldn't read the card's sample rate")?;

    println!("Measuring for {seconds} seconds at {rate} Hz...");
    let points = sample(&format!("{pcm}/status"), seconds);
    drop(silence);
    let e = measure::estimate(&points, rate, rate * interval / 1e6)
        .ok_or("couldn't measure: the card stopped, or the computer was too busy. Try again")?;

    let verdict = e.verdict();
    let (word, meaning) = explain(verdict);
    println!("\n{word}: about {:.1} lost packets per second", e.lost.max(0.0));
    println!("{meaning}\n");
    let windows: Vec<String> = e.windows.iter().map(|w| format!("{w:+.1}")).collect();
    println!("Every {} s: {}  (overall {:+.2}, {:+.0} ppm)", measure::WINDOW, windows.join(" "), e.lost, e.ppm);
    let columns = [
        now(),
        card.name,
        card.port,
        card.controller,
        format!("{:.2}", e.lost),
        format!("{:.0}", e.ppm),
        word.to_string(),
        note.to_string(),
    ];
    save(&columns).map_err(|e| format!("couldn't save the result: {e}"))
}

fn explain(v: Verdict) -> (&'static str, &'static str) {
    match v {
        Verdict::Clean => (
            "CLEAN",
            "No sign of lost packets. Test again after ten minutes or so: a fresh connection\ncan look fine at first.",
        ),
        Verdict::Clock => (
            "PROBABLY CLEAN",
            "The rate is slightly off but steady, which is usually just the card's clock and\nnot lost packets. Compare it with another cable or port to be sure.",
        ),
        Verdict::SomeLoss => (
            "SOME LOSS",
            "Packets seem to be going missing. Try another cable, then another port, then a\nport on another USB controller (lsusb -t shows them).",
        ),
        Verdict::Bad => (
            "BAD",
            "Many packets seem to be going missing. Try another cable, then another port,\nthen a port on another USB controller (lsusb -t shows them).",
        ),
        Verdict::Unclear => ("UNCLEAR", "The rate wasn't what was expected. Run it again, for longer: --seconds 120"),
    }
}

/// Waits for the card to start playing, then a moment longer for it to settle.
fn wait_until_running(card: u32) -> Option<(u32, u32)> {
    let start = Instant::now();
    while card::running_pcm(card).is_none() {
        if start.elapsed() > Duration::from_secs(6) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(1500));
    card::running_pcm(card)
}

/// Prints a line, and doesn't mind if a pipe such as `| head` has closed.
fn say(line: &str) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// The sample rate from the text of a hw_params file.
fn rate(params: &str) -> Option<f64> {
    card::field(params, "rate")?.split(' ').next()?.parse().ok().filter(|r| *r > 0.0)
}

/// Reads the playback position every 4 ms.
fn sample(status: &str, seconds: u32) -> Vec<(f64, u64)> {
    let start = Instant::now();
    let length = Duration::from_secs(seconds.into());
    let mut points = Vec::new();
    while start.elapsed() < length {
        let before = start.elapsed();
        let Ok(text) = fs::read_to_string(status) else { return Vec::new() };
        let took = start.elapsed() - before;
        if card::field(&text, "state") != Some("RUNNING") {
            return Vec::new();
        }
        // A slow read means we were interrupted, so the time can't be trusted.
        if took < Duration::from_micros(500)
            && let Some(p) = card::field(&text, "hw_ptr").and_then(|p| p.parse().ok())
        {
            points.push((before.as_secs_f64(), p));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    points
}

fn log_path() -> Option<PathBuf> {
    let var = |n| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
    let state = var("XDG_STATE_HOME").or_else(|| Some(var("HOME")?.join(".local/state")))?;
    Some(state.join("cracklecheck.tsv"))
}

fn save(columns: &[String]) -> std::io::Result<()> {
    let Some(path) = log_path() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path)?;
    if f.metadata()?.len() == 0 {
        writeln!(f, "when\tcard\tport\tcontroller\tlost/s\tppm\tresult\tnote")?;
    }
    let clean: Vec<String> = columns.iter().map(|c| c.replace(['\t', '\n', '\r'], " ")).collect();
    writeln!(f, "{}", clean.join("\t"))
}

fn show_log() -> Result<(), String> {
    let text = log_path().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    if text.is_empty() {
        say("Nothing logged yet.");
    }
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    let width = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count()).max().unwrap_or(0);
    for r in &rows {
        let line: String = r.iter().enumerate().map(|(i, c)| format!("{c:<w$}  ", w = width(i))).collect();
        say(line.trim_end());
    }
    Ok(())
}

/// The local date and time. The standard library doesn't know the time zone.
fn now() -> String {
    let out = Command::new("date").arg("+%Y-%m-%d %H:%M").output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &str) -> Result<Action, String> {
        parse(a.split_whitespace().map(String::from))
    }

    #[test]
    fn reads_the_command_line() {
        assert_eq!(args("new cable"), Ok(Action::Check { card: None, seconds: 30, note: "new cable".into() }));
        assert_eq!(args("-c X4 -s 60 a"), Ok(Action::Check { card: Some("X4".into()), seconds: 60, note: "a".into() }));
        assert_eq!(args("--log"), Ok(Action::Log));
        assert!(args("-s 5").is_err() && args("--card").is_err() && args("--nope").is_err());
    }

    #[test]
    fn reads_the_rate() {
        assert_eq!(rate("access: MMAP_INTERLEAVED\nrate: 44100 (44100/1)\n"), Some(44100.0));
        assert_eq!(rate("closed\n"), None);
    }

    /// Needs a sound card that isn't necessarily USB: run with --ignored.
    #[test]
    #[ignore = "plays silence on a real card, set CRACKLECHECK_CARD"]
    fn measures_a_real_card() {
        let n: u32 = std::env::var("CRACKLECHECK_CARD").unwrap().parse().unwrap();
        let silence = silence::Silence::play(n, 30).unwrap();
        let running = wait_until_running(n);
        silence.unlink();
        let (d, s) = running.expect("not playing");
        let pcm = format!("/proc/asound/card{n}/pcm{d}p/sub{s}");
        let r = rate(&fs::read_to_string(format!("{pcm}/hw_params")).unwrap()).unwrap();
        let e = measure::estimate(&sample(&format!("{pcm}/status"), 20), r, r / 8000.0).unwrap();
        println!("{r} Hz, {:+.1} ppm, windows {:?}, {:?}", e.ppm, e.windows, e.verdict());
        assert!(e.ppm.abs() < 500.0);
    }
}
