//! Headless spike: runs the real application in `iced_test`'s `Emulator`
//! (subscriptions and tasks included) against the actual J-Station, then
//! captures a screenshot, to evaluate headless layout iteration.
//!
//! Requires the J-Station to be connected and no other instance of this
//! application to be running. Run with:
//!
//! ```sh
//! cargo test headless_spike -- --ignored --nocapture
//! ```
//!
//! Environment variables:
//! - `SPIKE_SECS`: how long to run before capturing (default: 20)
//! - `SPIKE_PNG`: output path (default: `target/headless-spike.png`)
//! - `SPIKE_HEIGHT`: viewport height in logical pixels (default: 800), use a
//!   tall value to capture the full scrollable content
//! - `SPIKE_WIDTH`: viewport width in logical pixels (default: 800)
//! - `SPIKE_PANEL`: open a modal before capturing (`midi`, `store`, `utility`,
//!   `tuner`, `import_export`)
//! - `SPIKE_BANK`: select a programs bank before capturing (`user`, `factory`)
//! - `SPIKE_BANK_PUMP_MS`: pump duration after a bank selection, in
//!   milliseconds (default: `SPIKE_SECS` seconds). Use a short value to
//!   capture while a factory bank download is still running
//! - `SPIKE_CONFIRM_BANK`: path of a bank dump file, opens its import
//!   confirmation before capturing
//! - `SPIKE_CONFIRM_PROGRAM`: same for a single program dump file
//! - `SPIKE_RESTORE`: path of a bank dump file, starts its restore before
//!   capturing, writing programs to the device

use std::time::{Duration, Instant};

use iced_test::emulator::{Event, Mode};
use iced_test::runtime::futures::futures::channel::mpsc;
use iced_test::Emulator;

use crate::jstation::data::{ProgramId, ProgramNb, ProgramsBank};
use crate::jstation::prelude::*;

#[test]
#[ignore = "requires the J-Station hardware"]
fn headless_screenshot() {
    let program = crate::application();
    let theme = iced::Theme::Dark;

    let (sender, mut receiver) = mpsc::channel(100);
    let width = std::env::var("SPIKE_WIDTH")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(800.0);
    let height = std::env::var("SPIKE_HEIGHT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(800.0);
    let mut emulator = Emulator::new(
        sender,
        &program,
        Mode::Immediate,
        iced::Size::new(width, height),
    );

    let secs = std::env::var("SPIKE_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);

    macro_rules! pump {
        ($duration:expr) => {
            let start = Instant::now();
            while start.elapsed() < $duration {
                if let Some(event) = receiver.try_next().ok().flatten() {
                    match event {
                        Event::Action(action) => emulator.perform(&program, action),
                        Event::Failed(instruction) => {
                            panic!("instruction failed: {instruction}")
                        }
                        Event::Ready => {}
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        };
    }

    pump!(Duration::from_secs(secs));

    if let Ok(bank) = std::env::var("SPIKE_BANK") {
        let message = match bank.as_str() {
            "user" => Some(super::Message::SelectProgramsBank(ProgramsBank::User)),
            "factory" => Some(super::Message::SelectProgramsBank(ProgramsBank::Factory)),
            _ => None,
        };
        if let Some(message) = message {
            emulator.update(&program, message);

            let pump_ms = std::env::var("SPIKE_BANK_PUMP_MS")
                .ok()
                .and_then(|value| value.parse().ok())
                .map(Duration::from_millis)
                .unwrap_or(Duration::from_secs(secs));

            // Allow time for a factory bank download to complete.
            pump!(pump_ms);
        }
    }

    if let Ok(panel) = std::env::var("SPIKE_PANEL") {
        let message = match panel.as_str() {
            "midi" => Some(super::Message::ShowMidiConnection),
            "store" => Some(super::Message::ShowStoreTo),
            "utility" => Some(super::Message::ShowUtilitySettings),
            "tuner" => Some(super::Message::ShowTuner),
            "import_export" => Some(super::Message::ShowImportExport),
            _ => None,
        };
        if let Some(message) = message {
            emulator.update(&program, message);
            pump!(Duration::from_millis(300));
        }
    }

    for (var, kind) in [
        ("SPIKE_CONFIRM_BANK", super::DumpKind::Bank),
        ("SPIKE_CONFIRM_PROGRAM", super::DumpKind::Program),
    ] {
        if let Ok(path) = std::env::var(var) {
            emulator.update(&program, super::Message::ShowImportExport);
            emulator.update(&program, super::Message::Import(kind, Some(path.into())));
            pump!(Duration::from_millis(300));
        }
    }

    if let Ok(path) = std::env::var("SPIKE_RESTORE") {
        emulator.update(&program, super::Message::ShowImportExport);
        emulator.update(
            &program,
            super::Message::Import(super::DumpKind::Bank, Some(path.into())),
        );
        emulator.update(&program, super::Message::AcceptImport);
        pump!(Duration::from_millis(300));
    }

    let shot = emulator.screenshot(&program, &theme, 2.0);
    let (app, _window) = emulator.into_state();

    let connected = app.jstation.iface().is_connected();
    let current = app.jstation.cur_prog_id();
    let loaded = ProgramNb::enumerate()
        .filter(|nb| app.jstation.get_program(ProgramId::new_user(*nb)).is_some())
        .count();

    eprintln!("connected: {connected}");
    eprintln!("current program: {current:?}");
    eprintln!("user programs loaded: {loaded}");

    let path =
        std::env::var("SPIKE_PNG").unwrap_or_else(|_| "target/headless-spike.png".to_string());
    let file = std::fs::File::create(&path).expect("create screenshot file");

    let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);

    let mut writer = encoder.write_header().expect("write PNG header");
    writer.write_image_data(&shot.rgba).expect("write PNG data");
    writer.finish().expect("finish PNG");

    eprintln!("screenshot written to {path}");

    assert!(connected, "headless run did not connect to the J-Station");
    assert!(current.is_some(), "no current program after headless run");
}
