//! Keeps the connection to the selected Apple TV and carries out what the user asks for.

mod machine;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    thread,
};

use companion::{
    Button, ButtonState, DeviceName, Discovery, DiscoveryEvent, PairingCode, PowerState, Result,
    TextFocus, TouchPhase, TouchPoint,
};

use crate::settings::SettingsFile;
use machine::{Input, Machine};

/// Something the user asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Control an Apple TV, and pair with it first if necessary.
    Select(DeviceName),
    /// Try a pairing code.
    SubmitCode(PairingCode),
    /// Return to the list of Apple TVs.
    Leave,
    /// Close the connection until the user needs it again. The Apple TV releases every button.
    Suspend,
    /// Open the connection again.
    Resume,
    /// Press or release a button.
    Button(Button, ButtonState),
    /// Continue a swipe.
    Touch(TouchPhase, TouchPoint),
    /// Replace the text of the focused text field.
    SetText(String),
    /// Stop offering to open the application at login, because the user decided.
    SetAtLogin(AtLogin),
}

/// What happens to the application at login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtLogin {
    /// macOS opens it.
    Open,
    /// It stays closed until the user opens it.
    StayClosed,
}

/// Everything the interface shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The Apple TVs on the network, sorted by name.
    pub devices: Vec<ListedDevice>,
    /// What the user is doing.
    pub stage: Stage,
    /// A problem the user should know about.
    pub notice: Option<String>,
    /// Whether to ask the user if the application should open at login.
    pub offers_login: bool,
}

/// An Apple TV on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedDevice {
    /// The name its owner gave it.
    pub name: DeviceName,
    /// The product name of its model.
    pub model: &'static str,
    /// Whether it can be controlled.
    pub access: Access,
}

/// Whether an Apple TV can be controlled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// The Apple TV is paired with this Mac.
    Paired,
    /// The Apple TV must be paired first.
    Unpaired,
    /// The Apple TV's settings prevent pairing.
    Restricted,
}

/// What the user is doing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Stage {
    /// Choosing an Apple TV.
    #[default]
    Choosing,
    /// Pairing with an Apple TV.
    Pairing {
        /// The Apple TV.
        device: DeviceName,
        /// How far pairing got.
        step: PairingStep,
    },
    /// Controlling an Apple TV.
    Controlling(Remote),
}

/// How far pairing got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingStep {
    /// The Apple TV was asked to show a code.
    Requesting,
    /// The Apple TV shows a code.
    AwaitingCode,
    /// The Apple TV checks the code.
    Checking,
}

/// The state of the Apple TV under control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// The Apple TV.
    pub device: DeviceName,
    /// Whether commands reach it.
    pub link: Link,
    /// Whether it sleeps, if it says so.
    pub power: Option<PowerState>,
    /// Its focused text field.
    pub text: TextFocus,
}

/// Whether commands reach an Apple TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// The first connection is not established yet.
    Connecting,
    /// Commands arrive, or will as soon as the connection is open again after a suspension.
    Connected,
    /// The connection was lost and is being restored.
    Reconnecting,
}

/// The latest snapshot, shared between threads.
type SharedSnapshot = Arc<Mutex<Arc<Snapshot>>>;

/// Controls Apple TVs on a thread of its own, until it is dropped.
pub struct Controller {
    /// Reaches the thread.
    inputs: Sender<Input>,
    /// What the thread published last.
    snapshot: SharedSnapshot,
}

impl Controller {
    /// Starts the thread. `client_name` is how Apple TVs refer to this Mac, and `on_change` runs
    /// after every new snapshot.
    pub fn start(
        settings: SettingsFile,
        client_name: String,
        on_change: impl Fn() + Send + 'static,
    ) -> Self {
        let (sender, receiver) = channel();
        let snapshot = SharedSnapshot::default();
        let inputs = sender.clone();
        let shared = Arc::clone(&snapshot);
        thread::spawn(move || {
            let publish = move |snapshot| {
                *shared.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(snapshot);
                on_change();
            };
            Machine::new(settings, client_name, sender, publish).run(&receiver);
        });
        Self { inputs, snapshot }
    }

    /// Searches the network for Apple TVs until the result is dropped.
    pub fn search(&self) -> Result<Discovery> {
        let inputs = self.inputs.clone();
        Discovery::start(move |event| drop(inputs.send(Input::Discovery(event))))
    }

    /// Reports a change to the Apple TVs on the network.
    pub fn discover(&self, event: DiscoveryEvent) {
        self.send_input(Input::Discovery(event));
    }

    /// Carries out a command after the ones sent before.
    pub fn send(&self, command: Command) {
        self.send_input(Input::Command(command));
    }

    /// Returns the latest snapshot.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        Arc::clone(&self.snapshot.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Hands something to the thread, which stops only when the controller is dropped.
    fn send_input(&self, input: Input) {
        let _ = self.inputs.send(input);
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.send_input(Input::Stop);
    }
}
