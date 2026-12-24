//! Virtual MIDI device for testing Patty without hardware (macOS only).
//!
//! Opens a virtual MIDI source whose name contains a device's port pattern (so Patty treats it as
//! that device) and plays a script of note presses.
//!
//! Usage:
//!   cargo run --example fake_midi -- --port "FM-1 (Patty test)" --channel 1 \
//!       --wait 3000 press:60:120 pause:500 press:62:900
//!
//! Steps:
//!   press:<note>:<ms>   note on, hold for <ms>, note off
//!   on:<note> / off:<note>
//!   pause:<ms>
//! `--wait <ms>` waits before the first step so Patty's 1 s port scan can connect.

#[cfg(target_os = "macos")]
fn main() {
    if let Err(e) = imp::run(std::env::args().skip(1).collect()) {
        eprintln!("fake_midi: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("fake_midi: virtual MIDI ports are only supported on macOS");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
mod imp {
    use midir::MidiOutput;
    use midir::os::unix::VirtualOutput;
    use std::thread::sleep;
    use std::time::Duration;

    #[derive(Debug, PartialEq)]
    pub enum Step {
        Press { note: u8, ms: u64 },
        On(u8),
        Off(u8),
        Pause(u64),
    }

    pub struct Args {
        pub port: String,
        pub channel: u8,
        pub wait_ms: u64,
        pub steps: Vec<Step>,
    }

    fn num<T: std::str::FromStr>(s: &str, what: &str) -> Result<T, String> {
        s.parse().map_err(|_| format!("invalid {what}: {s}"))
    }

    pub fn parse_step(s: &str) -> Result<Step, String> {
        let parts: Vec<&str> = s.split(':').collect();
        match parts.as_slice() {
            ["press", n, ms] => Ok(Step::Press {
                note: num(n, "note")?,
                ms: num(ms, "ms")?,
            }),
            ["on", n] => Ok(Step::On(num(n, "note")?)),
            ["off", n] => Ok(Step::Off(num(n, "note")?)),
            ["pause", ms] => Ok(Step::Pause(num(ms, "ms")?)),
            _ => Err(format!("unknown step: {s}")),
        }
    }

    pub fn parse_args(args: Vec<String>) -> Result<Args, String> {
        let mut port = None;
        let mut channel = 1u8;
        let mut wait_ms = 3000u64;
        let mut steps = Vec::new();
        let mut it = args.into_iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--port" => port = it.next(),
                "--channel" => {
                    channel = num(&it.next().ok_or("--channel needs a value")?, "channel")?
                }
                "--wait" => wait_ms = num(&it.next().ok_or("--wait needs a value")?, "wait")?,
                _ => steps.push(parse_step(&a)?),
            }
        }
        if !(1..=16).contains(&channel) {
            return Err(format!("channel must be 1-16: {channel}"));
        }
        Ok(Args {
            port: port.ok_or("--port is required")?,
            channel,
            wait_ms,
            steps,
        })
    }

    pub fn run(raw: Vec<String>) -> Result<(), String> {
        if raw.first().map(String::as_str) == Some("--list") {
            let input = midir::MidiInput::new("Patty fake_midi list").map_err(|e| e.to_string())?;
            for p in input.ports() {
                println!("{}", input.port_name(&p).unwrap_or_default());
            }
            return Ok(());
        }
        let args = parse_args(raw)?;
        let out = MidiOutput::new("Patty fake_midi").map_err(|e| e.to_string())?;
        let mut conn = out.create_virtual(&args.port).map_err(|e| e.to_string())?;
        let ch = args.channel - 1;
        let mut send = |on: bool, note: u8| -> Result<(), String> {
            let status = if on { 0x90 | ch } else { 0x80 | ch };
            let vel = if on { 100 } else { 0 };
            println!(
                "{} note {note} ch {}",
                if on { "on " } else { "off" },
                args.channel
            );
            conn.send(&[status, note, vel]).map_err(|e| e.to_string())
        };
        sleep(Duration::from_millis(args.wait_ms));
        for step in &args.steps {
            match *step {
                Step::Press { note, ms } => {
                    send(true, note)?;
                    sleep(Duration::from_millis(ms));
                    send(false, note)?;
                }
                Step::On(n) => send(true, n)?,
                Step::Off(n) => send(false, n)?,
                Step::Pause(ms) => sleep(Duration::from_millis(ms)),
            }
        }
        // Give Patty time to read the last message before the port disappears.
        sleep(Duration::from_millis(300));
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_steps_and_args() {
            assert_eq!(
                parse_step("press:60:120").unwrap(),
                Step::Press { note: 60, ms: 120 }
            );
            assert_eq!(parse_step("pause:5").unwrap(), Step::Pause(5));
            assert!(parse_step("press:x:1").is_err());
            let a = parse_args(
                ["--port", "FM-1 test", "--channel", "10", "on:36"]
                    .map(String::from)
                    .to_vec(),
            )
            .unwrap();
            assert_eq!(
                (a.port.as_str(), a.channel, a.steps.len()),
                ("FM-1 test", 10, 1)
            );
            assert!(parse_args(vec!["on:1".into()]).is_err());
        }
    }
}
