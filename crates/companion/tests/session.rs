//! Controls a fake Apple TV through the public interface.

use std::{
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use companion::{
    BundleId, Button, ButtonState, Credentials, Error, Event, PairSetup, PowerState, Session,
    TextFocus, TouchPhase, TouchPoint,
    fake::{FakeAppleTv, Received},
};

/// The name of the client.
const CLIENT_NAME: &str = "Test Mac";
/// How long to wait for an event.
const PATIENCE: Duration = Duration::from_secs(5);

/// Pairs with a device.
fn pair(device: &FakeAppleTv) -> Credentials {
    PairSetup::start(&[device.address()])
        .unwrap()
        .finish(&FakeAppleTv::CODE.parse().unwrap(), CLIENT_NAME)
        .unwrap()
}

/// Pairs with a device and connects to it.
fn connect(device: &FakeAppleTv) -> (Session, Receiver<Event>) {
    let (sender, events) = channel();
    let session = Session::connect(
        &[device.address()],
        &pair(device),
        CLIENT_NAME,
        move |event| drop(sender.send(event)),
    )
    .unwrap();
    (session, events)
}

#[test]
fn buttons_and_swipes_arrive_in_order() {
    let device = FakeAppleTv::start();
    let (mut session, _events) = connect(&device);
    session.button(Button::Up, ButtonState::Pressed).unwrap();
    session.button(Button::Up, ButtonState::Released).unwrap();
    for (phase, x) in [
        (TouchPhase::Began, 0.5),
        (TouchPhase::Moved, 0.75),
        (TouchPhase::Ended, 1.0),
    ] {
        session
            .touch(phase, TouchPoint::from_fractions(x, 0.5))
            .unwrap();
    }
    assert_eq!(
        device.received(5),
        [
            Received::Button(1, 1),
            Received::Button(1, 2),
            Received::Touch(1, [500, 500]),
            Received::Touch(3, [750, 500]),
            Received::Touch(4, [1000, 500]),
        ]
    );
}

#[test]
fn apps_are_sorted_and_can_be_launched() {
    let device = FakeAppleTv::start();
    let (mut session, _events) = connect(&device);
    let apps = session.apps().unwrap();
    let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
    assert_eq!(names, ["arcade", "Music", "Video"]);
    session.launch(&apps[1].id).unwrap();
    assert_eq!(
        device.received(1),
        [Received::Launch("com.example.music".to_owned())]
    );
    assert_eq!(apps[1].id, BundleId::from("com.example.music"));
}

#[test]
fn text_replaces_the_focused_field() {
    let device = FakeAppleTv::start();
    let (mut session, events) = connect(&device);
    assert_eq!(session.text_focus().unwrap(), TextFocus::Unfocused);
    assert_eq!(session.set_text("lost").unwrap(), TextFocus::Unfocused);

    device.focus_text(Some("old"));
    let focused = Event::Text(TextFocus::Focused("old".to_owned()));
    assert_eq!(events.recv_timeout(PATIENCE).unwrap(), focused);
    session.set_text("Ted Lasso").unwrap();
    device.wait_for_text("Ted Lasso");
    session.set_text("").unwrap();
    device.wait_for_text("");

    device.focus_text(None);
    let unfocused = Event::Text(TextFocus::Unfocused);
    assert_eq!(events.recv_timeout(PATIENCE).unwrap(), unfocused);
}

#[test]
fn power_changes_are_reported() {
    let device = FakeAppleTv::start();
    let (mut session, events) = connect(&device);
    assert_eq!(session.power_state().unwrap(), PowerState::Awake);
    session
        .button(Button::Sleep, ButtonState::Released)
        .unwrap();
    let asleep = Event::Power(PowerState::Asleep);
    assert_eq!(events.recv_timeout(PATIENCE).unwrap(), asleep);
    assert_eq!(session.power_state().unwrap(), PowerState::Asleep);
}

#[test]
fn a_lost_connection_is_reported() {
    let device = FakeAppleTv::start();
    let (mut session, events) = connect(&device);
    device.disconnect();
    assert_eq!(events.recv_timeout(PATIENCE).unwrap(), Event::Disconnected);
    assert!(matches!(
        session.button(Button::Home, ButtonState::Pressed),
        Err(Error::Disconnected)
    ));
}

#[test]
fn a_silent_device_times_out() {
    let device = FakeAppleTv::start();
    let (mut session, _events) = connect(&device);
    device.freeze();
    assert!(matches!(session.power_state(), Err(Error::Timeout)));
}

#[test]
fn a_forgotten_client_must_pair_again() {
    let device = FakeAppleTv::start();
    let credentials = pair(&device);
    device.forget_clients();
    let result = Session::connect(&[device.address()], &credentials, CLIENT_NAME, |_| {});
    assert!(matches!(result, Err(Error::CredentialsRejected)));
}

#[test]
fn buttons_reach_the_device_quickly() {
    /// The number of buttons to press.
    const PRESSES: usize = 1000;
    /// The slowest acceptable 99th percentile.
    const LIMIT: Duration = Duration::from_millis(20);

    let device = FakeAppleTv::start();
    let (mut session, _events) = connect(&device);
    let mut durations: Vec<Duration> = (0..PRESSES)
        .map(|_| {
            let start = Instant::now();
            session.button(Button::Up, ButtonState::Pressed).unwrap();
            start.elapsed()
        })
        .collect();
    durations.sort();
    let p99 = durations[PRESSES * 99 / 100];
    assert!(p99 < LIMIT, "p99 is {p99:?}");
}
