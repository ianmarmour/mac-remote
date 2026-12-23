//! The state machine behind the controller.

use std::{
    collections::{BTreeMap, VecDeque},
    mem,
    net::SocketAddr,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use companion::{
    Credentials, Device, DeviceName, DiscoveryEvent, Error, Event, PairSetup, PairingCode,
    PairingSupport, PowerState, Result, Session, TextFocus,
};
use tracing::{info, warn};

use super::{Access, Command, Link, ListedDevice, PairingStep, Remote, Snapshot, Stage};
use crate::settings::{Settings, SettingsFile};

/// How long to wait before each attempt to restore a connection. The last delay repeats.
const RETRY_DELAYS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
];
/// How long a connection may be idle before it is checked.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(15);

/// How long opening a connection again may take before the user should know about it.
const RESUME_PATIENCE: Duration = Duration::from_secs(3);

/// Something the controller reacts to.
pub enum Input {
    /// The user asked for something.
    Command(Command),
    /// The Apple TVs on the network changed.
    Discovery(DiscoveryEvent),
    /// An attempt finished.
    Finished(AttemptId, Outcome),
    /// Something happened on the Apple TV that an attempt connected to.
    Session(AttemptId, Event),
    /// The application no longer needs the controller.
    Stop,
}

/// Tells attempts apart, so that late results of abandoned ones can be ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttemptId(u64);

/// The result of something that runs on another thread, because it can take seconds.
pub enum Outcome {
    /// The Apple TV shows a code, or refused.
    CodeShown(Result<PairSetup>),
    /// The code was right and the new credentials work, or not.
    Paired(Result<(Credentials, Session)>),
    /// The connection is ready, or failed.
    Connected(Result<Session>),
}

/// What the controller is busy with.
enum Activity {
    /// Nothing, until the user chooses an Apple TV.
    Choosing,
    /// Pairing with an Apple TV.
    Pairing(Device, Pairing),
    /// Controlling an Apple TV.
    Controlling(Target),
}

/// How far pairing got.
enum Pairing {
    /// The Apple TV was asked to show a code.
    Requesting,
    /// The Apple TV shows a code.
    AwaitingCode(PairSetup),
    /// The Apple TV checks the code.
    Checking,
}

/// The Apple TV under control.
struct Target {
    /// Its name.
    name: DeviceName,
    /// Where it was last found. Empty until then.
    addresses: Vec<SocketAddr>,
    /// Proves that this Mac is paired.
    credentials: Credentials,
    /// The connection.
    connection: Connection,
    /// What waits for the connection after a suspension, for as long as it should return soon.
    resumption: Option<Resumption>,
    /// How many times connecting failed in a row.
    failures: usize,
    /// Whether a connection was established before.
    history: History,
    /// Whether it sleeps, if it says so.
    power: Option<PowerState>,
    /// Its focused text field.
    text: TextFocus,
}

/// The connection to the Apple TV under control.
enum Connection {
    /// There is none until the user needs it.
    Suspended,
    /// There is none until the Apple TV is found, or until a point in time.
    Waiting(Option<Instant>),
    /// An attempt is running.
    Connecting,
    /// Commands arrive. The point in time is when the last one did.
    Connected(Session, Instant),
}

/// What waits for the connection after a suspension.
struct Resumption {
    /// When to stop waiting.
    deadline: Instant,
    /// What to send to the Apple TV, in order.
    commands: Vec<Command>,
}

/// Whether a connection was established before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum History {
    /// The first connection is not established yet.
    New,
    /// There was a connection.
    Established,
}

impl Target {
    /// Selects a paired Apple TV.
    fn new(name: DeviceName, addresses: Vec<SocketAddr>, credentials: Credentials) -> Self {
        Self {
            name,
            addresses,
            credentials,
            connection: Connection::Waiting(None),
            resumption: None,
            failures: 0,
            history: History::New,
            power: None,
            text: TextFocus::Unfocused,
        }
    }

    /// Schedules the next attempt to connect.
    fn wait(&mut self) {
        let delay = RETRY_DELAYS[self.failures.min(RETRY_DELAYS.len() - 1)];
        self.failures += 1;
        self.connection = Connection::Waiting(Some(Instant::now() + delay));
        self.resumption = None;
        self.text = TextFocus::Unfocused;
    }

    /// Closes the connection.
    fn suspend(&mut self) {
        self.connection = Connection::Suspended;
        self.resumption = None;
        self.history = History::New;
        self.text = TextFocus::Unfocused;
    }

    /// Prepares for a new connection after a suspension.
    fn resume(&mut self) {
        if self.is_expected() {
            self.resumption = Some(Resumption {
                deadline: Instant::now() + RESUME_PATIENCE,
                commands: Vec::new(),
            });
        }
        self.connection = Connection::Waiting(None);
        self.failures = 0;
    }

    /// Returns whether nothing speaks against a quick connection.
    fn is_expected(&self) -> bool {
        self.failures == 0 && !self.addresses.is_empty()
    }

    /// Returns whether commands reach the Apple TV, now or soon.
    fn link(&self) -> Link {
        match (&self.connection, self.history) {
            (Connection::Connected(..), _) => Link::Connected,
            // The user sees this first when the remote opens again.
            (Connection::Suspended, _) if self.is_expected() => Link::Connected,
            _ if self.resumption.is_some() => Link::Connected,
            (_, History::New) => Link::Connecting,
            (_, History::Established) => Link::Reconnecting,
        }
    }

    /// Returns when something must happen without any input.
    fn deadline(&self) -> Option<Instant> {
        let connection = match &self.connection {
            Connection::Suspended => None,
            Connection::Waiting(retry) => *retry,
            Connection::Connecting => None,
            Connection::Connected(_, last_exchange) => Some(*last_exchange + HEARTBEAT_INTERVAL),
        };
        let resumption = self.resumption.as_ref().map(|wait| wait.deadline);
        connection.into_iter().chain(resumption).min()
    }
}

/// The state machine. `publish` receives every new snapshot.
pub struct Machine<F> {
    /// Where the settings are stored.
    file: SettingsFile,
    /// The paired Apple TVs.
    settings: Settings,
    /// How Apple TVs refer to this Mac.
    client_name: String,
    /// Reaches this state machine from other threads.
    inputs: Sender<Input>,
    /// Receives every new snapshot.
    publish: F,
    /// What was published last.
    published: Snapshot,
    /// The Apple TVs on the network.
    devices: BTreeMap<DeviceName, Device>,
    /// What the controller is busy with.
    activity: Activity,
    /// The latest attempt.
    attempt: AttemptId,
    /// A problem the user should know about.
    notice: Option<String>,
}

impl<F: Fn(Snapshot)> Machine<F> {
    /// Loads the settings and selects the last used Apple TV.
    pub fn new(file: SettingsFile, client_name: String, inputs: Sender<Input>, publish: F) -> Self {
        let (settings, notice) = match file.load() {
            Ok(settings) => (settings, None),
            Err(error) => {
                warn!(%error, "settings not loaded");
                (Settings::default(), Some(sentence(&error)))
            }
        };
        let last_device = settings.last_device.as_ref();
        let activity = match last_device.and_then(|name| settings.devices.get_key_value(name)) {
            Some((name, credentials)) => {
                Activity::Controlling(Target::new(name.clone(), Vec::new(), credentials.clone()))
            }
            None => Activity::Choosing,
        };
        Self {
            file,
            settings,
            client_name,
            inputs,
            publish,
            published: Snapshot::default(),
            devices: BTreeMap::new(),
            activity,
            attempt: AttemptId::default(),
            notice,
        }
    }

    /// Reacts to inputs until one of them says to stop.
    pub fn run(mut self, receiver: &Receiver<Input>) {
        let mut queue = VecDeque::new();
        loop {
            let snapshot = self.snapshot();
            if snapshot != self.published {
                self.published = snapshot.clone();
                (self.publish)(snapshot);
            }
            if queue.is_empty() {
                match self.wait(receiver) {
                    Ok(input) => queue.push_back(input),
                    Err(RecvTimeoutError::Timeout) => self.act_on_deadline(),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            queue.extend(receiver.try_iter());
            match queue.pop_front() {
                Some(Input::Stop) => return,
                Some(input) if is_outdated(&input, &queue) => {}
                Some(input) => self.handle(input),
                None => {}
            }
        }
    }

    /// Waits for the next input or deadline.
    fn wait(&self, receiver: &Receiver<Input>) -> std::result::Result<Input, RecvTimeoutError> {
        let deadline = match &self.activity {
            Activity::Controlling(target) => target.deadline(),
            _ => None,
        };
        match deadline {
            Some(deadline) => {
                receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }

    /// Restores the connection, or checks that it still works.
    fn act_on_deadline(&mut self) {
        let Activity::Controlling(target) = &mut self.activity else {
            return;
        };
        let is_late = |wait: &mut Resumption| wait.deadline <= Instant::now();
        if target.resumption.take_if(is_late).is_some() {
            info!(device = %target.name, "still not connected");
            return;
        }
        match target.connection {
            Connection::Waiting(_) => self.connect(),
            Connection::Suspended | Connection::Connecting => {}
            Connection::Connected(..) => self.refresh_power(),
        }
    }

    /// Reacts to an input.
    fn handle(&mut self, input: Input) {
        match input {
            Input::Command(command) => self.obey(command),
            Input::Discovery(DiscoveryEvent::Found(device)) => self.add_device(device),
            Input::Discovery(DiscoveryEvent::Lost(name)) => drop(self.devices.remove(&name)),
            Input::Finished(attempt, outcome) if attempt == self.attempt => match outcome {
                Outcome::CodeShown(result) => self.finish_request(result),
                Outcome::Paired(result) => self.finish_pairing(result),
                Outcome::Connected(result) => self.finish_connecting(result),
            },
            Input::Session(attempt, event) if attempt == self.attempt => self.observe(event),
            Input::Finished(..) | Input::Session(..) | Input::Stop => {}
        }
    }

    /// Carries out a command.
    fn obey(&mut self, command: Command) {
        self.notice = None;
        let Some(command) = self.postpone(command) else {
            return;
        };
        match command {
            Command::Select(name) => self.select(&name),
            Command::SubmitCode(code) => self.submit(code),
            Command::Leave => self.leave(),
            Command::Suspend => self.suspend(),
            Command::Resume => self.resume(),
            Command::SetAtLogin(_) => self.end_offer(),
            Command::Button(button, state) => {
                self.exchange(|session| session.button(button, state));
            }
            Command::Touch(phase, point) => {
                self.exchange(|session| session.touch(phase, point));
            }
            Command::SetText(text) => {
                if let Some(focus) = self.exchange(|session| session.set_text(&text)) {
                    self.observe(Event::Text(focus));
                }
            }
        }
    }

    /// Keeps a command for the Apple TV if the connection should return soon. Returns any other one.
    fn postpone(&mut self, command: Command) -> Option<Command> {
        let is_for_device = matches!(
            command,
            Command::Button(..) | Command::Touch(..) | Command::SetText(_)
        );
        if is_for_device
            && let Activity::Controlling(target) = &mut self.activity
            && let Some(resumption) = &mut target.resumption
        {
            resumption.commands.push(command);
            return None;
        }
        Some(command)
    }

    /// Remembers an Apple TV, and connects to it if it is the one to control.
    fn add_device(&mut self, device: Device) {
        if let Activity::Controlling(target) = &mut self.activity
            && target.name == device.name
            && target.addresses != device.addresses
        {
            target.addresses.clone_from(&device.addresses);
            if matches!(target.connection, Connection::Waiting(_)) {
                self.connect();
            }
        }
        self.devices.insert(device.name.clone(), device);
    }

    /// Connects to an Apple TV if it is paired, and pairs otherwise.
    fn select(&mut self, name: &DeviceName) {
        let Some(device) = self.devices.get(name).cloned() else {
            return;
        };
        if let Some(credentials) = self.settings.devices.get(name) {
            let target = Target::new(device.name, device.addresses, credentials.clone());
            self.activity = Activity::Controlling(target);
            self.connect();
        } else if device.pairing == PairingSupport::Available {
            self.request_code(device);
        }
    }

    /// Asks an Apple TV to show a code.
    fn request_code(&mut self, device: Device) {
        info!(device = %device.name, "pairing");
        let addresses = device.addresses.clone();
        self.activity = Activity::Pairing(device, Pairing::Requesting);
        self.attempt(move |_| Outcome::CodeShown(PairSetup::start(&addresses)));
    }

    /// Lets the user enter the code.
    fn finish_request(&mut self, result: Result<PairSetup>) {
        let Activity::Pairing(_, step) = &mut self.activity else {
            return;
        };
        match result {
            Ok(setup) => *step = Pairing::AwaitingCode(setup),
            Err(error) => self.give_up(&error),
        }
    }

    /// Pairs with a code, and connects to make sure that the credentials work.
    fn submit(&mut self, code: PairingCode) {
        let Activity::Pairing(device, step) = &mut self.activity else {
            return;
        };
        let setup = match mem::replace(step, Pairing::Checking) {
            Pairing::AwaitingCode(setup) => setup,
            other => {
                *step = other;
                return;
            }
        };
        let addresses = device.addresses.clone();
        let client_name = self.client_name.clone();
        self.attempt(move |on_event| {
            Outcome::Paired(setup.finish(&code, &client_name).and_then(|credentials| {
                let session = Session::connect(&addresses, &credentials, &client_name, on_event)?;
                Ok((credentials, session))
            }))
        });
    }

    /// Saves the credentials, or asks for the code again if it was wrong.
    fn finish_pairing(&mut self, result: Result<(Credentials, Session)>) {
        let Activity::Pairing(device, _) = &self.activity else {
            return;
        };
        let device = device.clone();
        match result {
            Ok((credentials, session)) => {
                self.settings
                    .devices
                    .insert(device.name.clone(), credentials.clone());
                let target = Target::new(device.name, device.addresses, credentials);
                self.activity = Activity::Controlling(target);
                self.finish_connecting(Ok(session));
            }
            Err(error @ Error::WrongCode) => {
                self.request_code(device);
                self.notice = Some(sentence(&error));
            }
            Err(error) => self.give_up(&error),
        }
    }

    /// Connects to the Apple TV under control, if its addresses are known.
    fn connect(&mut self) {
        let Activity::Controlling(target) = &mut self.activity else {
            return;
        };
        if target.addresses.is_empty() {
            return;
        }
        target.connection = Connection::Connecting;
        let addresses = target.addresses.clone();
        let credentials = target.credentials.clone();
        let client_name = self.client_name.clone();
        self.attempt(move |on_event| {
            Outcome::Connected(Session::connect(
                &addresses,
                &credentials,
                &client_name,
                on_event,
            ))
        });
    }

    /// Starts using a connection, or schedules another attempt.
    fn finish_connecting(&mut self, result: Result<Session>) {
        let Activity::Controlling(target) = &mut self.activity else {
            return;
        };
        match result {
            Ok(session) => {
                target.connection = Connection::Connected(session, Instant::now());
                let resumption = target.resumption.take();
                target.failures = 0;
                target.history = History::Established;
                let name = target.name.clone();
                info!(device = %name, "controlling");
                if self.settings.last_device.as_ref() != Some(&name) {
                    self.settings.last_device = Some(name);
                    self.save();
                }
                for command in resumption.into_iter().flat_map(|wait| wait.commands) {
                    self.obey(command);
                }
                self.describe();
            }
            Err(error @ Error::CredentialsRejected) => {
                self.settings.devices.remove(&target.name);
                self.settings.last_device = None;
                self.save();
                self.give_up(&error);
            }
            Err(error) => {
                warn!(device = %target.name, %error, "not connected");
                target.wait();
            }
        }
    }

    /// Asks a newly connected Apple TV for everything the interface shows.
    fn describe(&mut self) {
        self.refresh_power();
        let text = self.exchange(|session| tolerate(session.text_focus()));
        if let Some(Some(text)) = text {
            self.observe(Event::Text(text));
        }
    }

    /// Asks whether the Apple TV sleeps, which also proves that it still answers.
    fn refresh_power(&mut self) {
        if let Some(Some(power)) = self.exchange(|session| tolerate(session.power_state())) {
            self.observe(Event::Power(power));
        }
    }

    /// Reacts to something that happened on the Apple TV.
    fn observe(&mut self, event: Event) {
        let Activity::Controlling(target) = &mut self.activity else {
            return;
        };
        match event {
            Event::Power(power) => target.power = Some(power),
            Event::Text(text) => target.text = text,
            Event::Disconnected => {
                if matches!(target.connection, Connection::Connected(..)) {
                    target.wait();
                }
            }
        }
    }

    /// Uses the connection, if there is one. A failure closes it, unless the Apple TV merely
    /// declined.
    fn exchange<T>(&mut self, operation: impl FnOnce(&mut Session) -> Result<T>) -> Option<T> {
        let Activity::Controlling(target) = &mut self.activity else {
            return None;
        };
        let Connection::Connected(session, last_exchange) = &mut target.connection else {
            return None;
        };
        match operation(session) {
            Ok(value) => {
                *last_exchange = Instant::now();
                Some(value)
            }
            Err(error) => {
                warn!(device = %target.name, %error, "request failed");
                if matches!(error, Error::Declined(_)) {
                    *last_exchange = Instant::now();
                    self.notice = Some(sentence(&error));
                } else {
                    target.wait();
                }
                None
            }
        }
    }

    /// Returns to the list of Apple TVs because of a problem.
    fn give_up(&mut self, error: &Error) {
        warn!(%error, "gave up");
        self.leave();
        self.notice = Some(sentence(error));
    }

    /// Returns to the list of Apple TVs.
    fn leave(&mut self) {
        self.activity = Activity::Choosing;
        self.next_attempt();
    }

    /// Closes the connection to the Apple TV under control.
    fn suspend(&mut self) {
        if let Activity::Controlling(target) = &mut self.activity {
            info!(device = %target.name, "suspended");
            target.suspend();
            self.next_attempt();
        }
    }

    /// Connects to the Apple TV under control after a suspension.
    fn resume(&mut self) {
        if let Activity::Controlling(target) = &mut self.activity
            && matches!(target.connection, Connection::Suspended)
        {
            target.resume();
            self.connect();
        }
    }

    /// Remembers that the user decided whether the application opens at login. macOS knows the answer.
    fn end_offer(&mut self) {
        if !self.settings.login_decided {
            self.settings.login_decided = true;
            self.save();
        }
    }

    /// Stores the settings.
    fn save(&mut self) {
        if let Err(error) = self.file.save(&self.settings) {
            warn!(%error, "settings not saved");
            self.notice = Some(sentence(&error));
        }
    }

    /// Runs something on another thread. It receives a function that reports events.
    fn attempt(
        &mut self,
        work: impl FnOnce(Box<dyn Fn(Event) + Send>) -> Outcome + Send + 'static,
    ) {
        let attempt = self.next_attempt();
        let results = self.inputs.clone();
        let events = self.inputs.clone();
        thread::spawn(move || {
            let outcome = work(Box::new(move |event| {
                drop(events.send(Input::Session(attempt, event)));
            }));
            drop(results.send(Input::Finished(attempt, outcome)));
        });
    }

    /// Abandons the latest attempt and returns the identifier of the next one.
    fn next_attempt(&mut self) -> AttemptId {
        self.attempt.0 += 1;
        self.attempt
    }

    /// Describes the state to the interface.
    fn snapshot(&self) -> Snapshot {
        let stage = match &self.activity {
            Activity::Choosing => Stage::Choosing,
            Activity::Pairing(device, step) => Stage::Pairing {
                device: device.name.clone(),
                step: match step {
                    Pairing::Requesting => PairingStep::Requesting,
                    Pairing::AwaitingCode(_) => PairingStep::AwaitingCode,
                    Pairing::Checking => PairingStep::Checking,
                },
            },
            Activity::Controlling(target) => Stage::Controlling(Remote {
                device: target.name.clone(),
                link: target.link(),
                power: target.power,
                text: target.text.clone(),
            }),
        };
        // The offer can wait until the user knows that the application works.
        let is_connected =
            matches!(&stage, Stage::Controlling(remote) if remote.link == Link::Connected);
        Snapshot {
            offers_login: is_connected && !self.settings.login_decided,
            devices: self
                .devices
                .values()
                .map(|device| self.list(device))
                .collect(),
            stage,
            notice: self.notice.clone(),
        }
    }

    /// Describes a device to the interface.
    fn list(&self, device: &Device) -> ListedDevice {
        ListedDevice {
            name: device.name.clone(),
            model: device.model,
            access: if self.settings.devices.contains_key(&device.name) {
                Access::Paired
            } else {
                match device.pairing {
                    PairingSupport::Available => Access::Unpaired,
                    PairingSupport::Restricted => Access::Restricted,
                }
            },
        }
    }
}

/// Returns whether a later input replaces everything this one would do.
fn is_outdated(input: &Input, later: &VecDeque<Input>) -> bool {
    let sets_text = |input: &Input| matches!(input, Input::Command(Command::SetText(_)));
    sets_text(input) && later.iter().any(sets_text)
}

/// Accepts that some tvOS versions don't support a request.
fn tolerate<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::Declined(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Turns an error message into a sentence.
fn sentence(error: &impl ToString) -> String {
    let message = error.to_string();
    let mut characters = message.chars();
    match characters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), characters.as_str()),
        None => message,
    }
}
