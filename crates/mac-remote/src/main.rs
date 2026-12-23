//! Controls the Apple TVs on the local network from the menu bar of a Mac.

#[cfg(target_os = "macos")]
mod click;
#[cfg(target_os = "macos")]
mod glass;
#[cfg(target_os = "macos")]
mod login;
#[cfg(target_os = "macos")]
mod menu_bar;
#[cfg(target_os = "macos")]
mod overlay;
#[cfg(target_os = "macos")]
mod session;
#[cfg(target_os = "macos")]
mod status_icon;

use std::{
    env,
    error::Error,
    fs::{self, File},
    panic,
    path::Path,
    process,
    sync::Mutex,
};

use companion::Discovery;
#[cfg(target_os = "macos")]
use eframe::egui::{Color32, Context, Visuals};
use eframe::{
    App, CreationContext, Frame, NativeOptions,
    egui::{Ui, ViewportBuilder},
};
#[cfg(target_os = "macos")]
use mac_remote::controller::Command;
use mac_remote::{
    controller::Controller,
    interface::{Interface, WINDOW_SIZE},
    settings::SettingsFile,
};
#[cfg(target_os = "macos")]
use menu_bar::MenuBar;
#[cfg(target_os = "macos")]
use objc2_foundation::MainThreadMarker;
#[cfg(target_os = "macos")]
use tracing::warn;
use tracing::{error, info, level_filters::LevelFilter};
use tracing_subscriber::{filter::Targets, layer::SubscriberExt, util::SubscriberInitExt};

/// The name of the application, and of this Mac if it has none.
const APP_NAME: &str = "Mac Remote";
/// Where the settings are, relative to the home directory.
const SETTINGS_PATH: &str = "Library/Application Support/Mac Remote/settings.json";
/// Where the log is, relative to the home directory. The Console application lists it.
const LOG_PATH: &str = "Library/Logs/Mac Remote.log";

/// The parts of the application that write to the log. Others could write what the user types.
const LOGGED_CRATES: [&str; 2] = ["companion", "mac_remote"];

fn main() -> Result<(), Box<dyn Error>> {
    let home = env::home_dir().ok_or("the home directory is unknown")?;
    start_log(&home.join(LOG_PATH))?;
    info!(version = env!("CARGO_PKG_VERSION"), "started");
    run(&home).inspect_err(|error| error!(%error, "stopped"))
}

/// Runs the application until the user quits it.
fn run(home: &Path) -> Result<(), Box<dyn Error>> {
    let viewport = ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size(WINDOW_SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    #[cfg(target_os = "macos")]
    let viewport = MenuBar::attach(viewport);
    #[cfg(target_os = "macos")]
    if let Err(error) = overlay::prepare() {
        warn!(error, "the window stays a plain one");
    }
    let options = NativeOptions {
        viewport,
        ..NativeOptions::default()
    };
    let settings = SettingsFile::new(home.join(SETTINGS_PATH));
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|context| Ok(Box::new(MacRemote::new(context, settings)?))),
    )?;
    Ok(())
}

/// The running application.
struct MacRemote {
    /// Draws the window.
    interface: Interface,
    /// Carries out what the user asks for.
    controller: Controller,
    /// Searches the network.
    _discovery: Discovery,
    /// Shows and hides the window.
    #[cfg(target_os = "macos")]
    menu_bar: MenuBar,
}

impl MacRemote {
    /// Starts the threads behind the window.
    fn new(
        context: &CreationContext<'_>,
        settings: SettingsFile,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let ctx = context.egui_ctx.clone();
        let controller = Controller::start(settings, computer_name(), move || {
            ctx.request_repaint();
        });
        #[cfg(target_os = "macos")]
        if !controller.snapshot().login_decided && !login::is_opening() {
            // Comes first, because macOS asks the user about the search as well.
            login::ask(MainThreadMarker::new().ok_or("the application needs the main thread")?);
            controller.send(Command::DecideLogin);
        }
        Ok(Self {
            interface: Interface::new(&context.egui_ctx),
            _discovery: controller.search()?,
            controller,
            #[cfg(target_os = "macos")]
            menu_bar: MenuBar::new(&context.egui_ctx)?,
        })
    }
}

impl App for MacRemote {
    #[cfg(target_os = "macos")]
    fn logic(&mut self, ctx: &Context, _frame: &mut Frame) {
        self.menu_bar
            .update(ctx, &mut self.interface, &self.controller);
        self.menu_bar.apply_settings(ctx, &mut self.interface);
    }

    #[cfg(target_os = "macos")]
    fn clear_color(&self, _visuals: &Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let snapshot = self.controller.snapshot();
        for command in self.interface.show(ui, &snapshot) {
            self.controller.send(command);
        }
        #[cfg(target_os = "macos")]
        self.menu_bar.show_glass(ui.ctx(), &self.interface);
    }
}

/// Starts a new log, and adds crashes to it.
fn start_log(path: &Path) -> std::io::Result<()> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    let layer = tracing_subscriber::fmt::layer()
        .with_writer(Mutex::new(File::create(path)?))
        .with_ansi(false);
    let crates = LOGGED_CRATES.map(|name| (name, LevelFilter::DEBUG));
    tracing_subscriber::registry()
        .with(layer)
        .with(Targets::from_iter(crates))
        .init();
    panic::set_hook(Box::new(|crash| error!(%crash, "crashed")));
    Ok(())
}

/// Returns the name the owner gave this Mac.
fn computer_name() -> String {
    process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| APP_NAME.to_owned())
}
