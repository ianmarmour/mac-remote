//! Drives the controller against a fake Apple TV.

use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use companion::{
    Button, ButtonState, Device, DiscoveryEvent, PairingSupport, PowerState, TextFocus, TouchPhase,
    TouchPoint,
    fake::{FakeAppleTv, Received},
};
use mac_remote::{
    controller::{
        Access, AtLogin, Command, Controller, Link, PairingStep, Remote, Snapshot, Stage,
    },
    settings::SettingsFile,
};
use tempfile::{TempDir, tempdir};

/// The name of the fake Apple TV.
const DEVICE_NAME: &str = "Living Room";
/// The name of the client.
const CLIENT_NAME: &str = "Test Mac";
/// How long to wait for the controller. Noticing a silent device takes the longest.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long to wait between two looks at the controller.
const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// Returns the settings file in a directory.
fn settings(directory: &TempDir) -> SettingsFile {
    SettingsFile::new(directory.path().join("settings.json"))
}

/// Starts a controller that found a device.
fn start(directory: &TempDir, device: &FakeAppleTv, pairing: PairingSupport) -> Controller {
    let controller = Controller::start(settings(directory), CLIENT_NAME.to_owned(), || {});
    discover(&controller, device, pairing);
    controller
}

/// Lets a controller find a device.
fn discover(controller: &Controller, device: &FakeAppleTv, pairing: PairingSupport) {
    controller.discover(DiscoveryEvent::Found(Device {
        name: DEVICE_NAME.into(),
        model: "Apple TV",
        addresses: vec![device.address()],
        pairing,
    }));
}

/// Waits until the controller publishes a snapshot that meets a condition.
fn wait(controller: &Controller, condition: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let start = Instant::now();
    loop {
        let snapshot = controller.snapshot();
        if condition(&snapshot) {
            return snapshot;
        }
        assert!(start.elapsed() < PATIENCE, "stuck at {snapshot:?}");
        thread::sleep(POLL_INTERVAL);
    }
}

/// Waits until the remote meets a condition.
fn wait_for_remote(controller: &Controller, condition: impl Fn(&Remote) -> bool) {
    wait(controller, |snapshot| match &snapshot.stage {
        Stage::Controlling(remote) => condition(remote),
        _ => false,
    });
}

/// Waits for a step of pairing.
fn wait_for_step(controller: &Controller, expected: PairingStep) -> Arc<Snapshot> {
    wait(
        controller,
        |snapshot| matches!(&snapshot.stage, Stage::Pairing { step, .. } if *step == expected),
    )
}

/// Waits until the list of devices is shown with a device.
fn wait_for_list(controller: &Controller, access: Access) -> Arc<Snapshot> {
    wait(controller, |snapshot| {
        snapshot.stage == Stage::Choosing
            && snapshot.devices.first().map(|device| device.access) == Some(access)
    })
}

/// Enters a code.
fn submit(controller: &Controller, code: &str) {
    controller.send(Command::SubmitCode(code.parse().unwrap()));
}

/// Starts a controller, pairs with a device, and connects to it.
fn connect(directory: &TempDir, device: &FakeAppleTv) -> Controller {
    let controller = start(directory, device, PairingSupport::Available);
    wait_for_list(&controller, Access::Unpaired);
    controller.send(Command::Select(DEVICE_NAME.into()));
    wait_for_step(&controller, PairingStep::AwaitingCode);
    submit(&controller, FakeAppleTv::CODE);
    wait_for_remote(&controller, |remote| remote.power.is_some());
    controller
}

#[test]
fn a_wrong_code_can_be_corrected() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = start(&directory, &device, PairingSupport::Available);
    controller.send(Command::Select(DEVICE_NAME.into()));
    wait_for_step(&controller, PairingStep::AwaitingCode);
    submit(&controller, "0000");
    wait(&controller, |snapshot| snapshot.notice.is_some());
    let snapshot = wait_for_step(&controller, PairingStep::AwaitingCode);
    let notice = "That code doesn't match the one on the screen.";
    assert_eq!(snapshot.notice.as_deref(), Some(notice));

    submit(&controller, FakeAppleTv::CODE);
    wait_for_remote(&controller, |remote| {
        remote.link == Link::Connected && remote.power == Some(PowerState::Awake)
    });
    assert_eq!(device.client_names(), [CLIENT_NAME]);
    assert_eq!(controller.snapshot().notice, None);
    let settings = settings(&directory).load().unwrap();
    assert_eq!(settings.last_device, Some(DEVICE_NAME.into()));
}

#[test]
fn the_last_device_is_reconnected_on_launch() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    drop(connect(&directory, &device));
    let controller = start(&directory, &device, PairingSupport::Restricted);
    wait_for_remote(&controller, |remote| remote.link == Link::Connected);

    controller.send(Command::Leave);
    wait_for_list(&controller, Access::Paired);
}

#[test]
fn commands_reach_the_device() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    controller.send(Command::Button(Button::Home, ButtonState::Pressed));
    controller.send(Command::Button(Button::Home, ButtonState::Released));
    let center = TouchPoint::from_fractions(0.5, 0.5);
    controller.send(Command::Touch(TouchPhase::Began, center));
    controller.send(Command::Touch(TouchPhase::Ended, center));
    controller.send(Command::Button(Button::Sleep, ButtonState::Released));
    assert_eq!(
        device.received(5),
        [
            Received::Button(7, 1),
            Received::Button(7, 2),
            Received::Touch(1, [500, 500]),
            Received::Touch(4, [500, 500]),
            Received::Button(12, 2),
        ]
    );
    wait_for_remote(&controller, |remote| {
        remote.power == Some(PowerState::Asleep)
    });
}

#[test]
fn typing_replaces_the_focused_text() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    device.focus_text(Some("old"));
    let focused = TextFocus::Focused("old".to_owned());
    wait_for_remote(&controller, |remote| remote.text == focused);
    for text in ["T", "Te", "Ted"] {
        controller.send(Command::SetText(text.to_owned()));
    }
    device.wait_for_text("Ted");
    device.focus_text(None);
    wait_for_remote(&controller, |remote| remote.text == TextFocus::Unfocused);
}

#[test]
fn a_lost_connection_is_restored_without_replaying_commands() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    device.disconnect();
    wait_for_remote(&controller, |remote| remote.link == Link::Reconnecting);
    controller.send(Command::Button(Button::Select, ButtonState::Pressed));
    wait_for_remote(&controller, |remote| remote.link == Link::Connected);
    controller.send(Command::Button(Button::Back, ButtonState::Pressed));
    assert_eq!(device.received(1), [Received::Button(5, 1)]);
}

#[test]
fn a_suspended_connection_opens_only_on_request() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    controller.send(Command::Suspend);
    device.wait_for_connections(0);
    controller.send(Command::Button(Button::Select, ButtonState::Pressed));

    // Finding the Apple TV again doesn't connect to it.
    controller.discover(DiscoveryEvent::Lost(DEVICE_NAME.into()));
    wait(&controller, |snapshot| snapshot.devices.is_empty());
    discover(&controller, &device, PairingSupport::Available);
    wait(&controller, |snapshot| !snapshot.devices.is_empty());
    device.wait_for_connections(0);

    controller.send(Command::Resume);
    controller.send(Command::Button(Button::Back, ButtonState::Pressed));
    assert_eq!(device.received(1), [Received::Button(5, 1)]);
}

#[test]
fn a_remote_that_opens_again_looks_and_works_as_before() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    let before = controller.snapshot();
    controller.send(Command::Suspend);
    device.wait_for_connections(0);
    assert_eq!(controller.snapshot(), before);
    controller.send(Command::Resume);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        controller.send(Command::Button(Button::PlayPause, state));
        assert_eq!(controller.snapshot(), before);
    }
    let pressed = [Received::Button(14, 1), Received::Button(14, 2)];
    assert_eq!(device.received(2), pressed);
    assert_eq!(controller.snapshot(), before);
}

#[test]
fn a_remote_that_opens_again_admits_a_slow_connection() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    controller.send(Command::Suspend);
    device.wait_for_connections(0);
    device.freeze();
    controller.send(Command::Resume);
    wait_for_remote(&controller, |remote| remote.link == Link::Connecting);
}

#[test]
fn a_remote_that_lost_its_connection_admits_it_when_it_opens_again() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    drop(device);
    wait_for_remote(&controller, |remote| remote.link == Link::Reconnecting);
    controller.send(Command::Suspend);
    wait_for_remote(&controller, |remote| remote.link == Link::Connecting);
}

#[test]
fn a_device_that_forgot_this_mac_must_be_paired_again() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    drop(connect(&directory, &device));
    device.forget_clients();
    let controller = start(&directory, &device, PairingSupport::Available);
    let snapshot = wait_for_list(&controller, Access::Unpaired);
    let notice = "The Apple TV no longer recognizes this Mac.";
    assert_eq!(snapshot.notice.as_deref(), Some(notice));
    let settings = settings(&directory).load().unwrap();
    assert!(settings.devices.is_empty());
}

#[test]
fn a_restricted_device_cannot_be_paired() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = start(&directory, &device, PairingSupport::Restricted);
    wait_for_list(&controller, Access::Restricted);
    controller.send(Command::Select(DEVICE_NAME.into()));
    // The controller reacts to this only after it carried out the command.
    controller.discover(DiscoveryEvent::Lost(DEVICE_NAME.into()));
    let snapshot = wait(&controller, |snapshot| snapshot.devices.is_empty());
    assert_eq!(snapshot.stage, Stage::Choosing);
}

#[test]
fn a_silent_device_is_noticed_without_commands() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    device.freeze();
    wait_for_remote(&controller, |remote| remote.link == Link::Reconnecting);
}

#[test]
fn buttons_reach_the_device_quickly() {
    /// The number of buttons to press.
    const PRESSES: usize = 500;
    /// The slowest acceptable 99th percentile.
    const LIMIT: Duration = Duration::from_millis(20);

    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = connect(&directory, &device);
    let mut durations: Vec<Duration> = (1..=PRESSES)
        .map(|count| {
            let start = Instant::now();
            controller.send(Command::Button(Button::Up, ButtonState::Pressed));
            device.received(count);
            start.elapsed()
        })
        .collect();
    durations.sort();
    let p99 = durations[PRESSES * 99 / 100];
    assert!(p99 < LIMIT, "p99 is {p99:?}");
}

#[test]
fn the_controller_offers_to_open_at_login_until_the_user_decides() {
    let (directory, device) = (tempdir().unwrap(), FakeAppleTv::start());
    let controller = start(&directory, &device, PairingSupport::Available);
    assert!(!wait_for_list(&controller, Access::Unpaired).offers_login);
    drop(controller);
    let controller = connect(&directory, &device);
    assert!(controller.snapshot().offers_login);
    controller.send(Command::SetAtLogin(AtLogin::StayClosed));
    wait(&controller, |snapshot| !snapshot.offers_login);
    drop(controller);
    let controller = start(&directory, &device, PairingSupport::Available);
    wait_for_remote(&controller, |remote| remote.power.is_some());
    assert!(!controller.snapshot().offers_login);
}
