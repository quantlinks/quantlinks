//! Live external radio modem lifecycle: USB serial RNode/KISS attachment,
//! bounded TX/RX queues, reconnect/backoff, and status reporting.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::doc_markdown,
    clippy::format_push_string,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    clippy::redundant_closure_for_method_calls,
    clippy::shadow_reuse,
    clippy::similar_names,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    reason = "radio worker uses monotonic reconnect timing, bounded formatting, and real-time polling outside sans-io cores"
)]

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use net_air_iface::{
    DriverStatus, HardwareSerialDriver, InterfaceDriver, InterfaceKind, RNodeRadioConfig,
};
use net_config::{RadioConfig, RadioKind};

use crate::error::DaemonError;

/// Maximum queued inbound radio frames waiting for parcel processing.
pub const MAX_RADIO_RX_QUEUE: usize = 64;
/// Reconnect delay after attachment or read/write failure.
const RECONNECT_DELAY: Duration = Duration::from_millis(250);
/// Serial polling interval while attached.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Normalized modem settings derived from validated [`RadioConfig`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioModemSettings {
    /// Modem protocol kind.
    pub kind: RadioKind,
    /// Serial device path or COM port name.
    pub device: String,
    /// Serial baud rate.
    pub baud: u32,
    /// E0 payload MTU.
    pub mtu: u16,
    /// Carrier frequency in Hz.
    pub frequency_hz: u32,
    /// Channel bandwidth in Hz.
    pub bandwidth_hz: u32,
    /// LoRa spreading factor.
    pub spreading_factor: u8,
    /// LoRa coding rate denominator.
    pub coding_rate: u8,
    /// Transmit power in dBm.
    pub tx_power_dbm: i8,
}

impl RadioModemSettings {
    /// Builds normalized settings from a validated enabled radio config.
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error when required fields are missing.
    pub fn from_config(config: &RadioConfig) -> Result<Self, DaemonError> {
        if !config.enabled {
            return Err(DaemonError::InvalidConfig(String::from(
                "radio is disabled",
            )));
        }
        let device = config
            .device
            .clone()
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("radio.device is required")))?;
        let frequency_hz = config.frequency_hz.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from("radio.frequency_hz is required"))
        })?;
        let bandwidth_khz = config.bandwidth_khz.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from("radio.bandwidth_khz is required"))
        })?;
        let spreading_factor = config.spreading_factor.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from("radio.spreading_factor is required"))
        })?;
        let coding_rate = config.coding_rate.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from("radio.coding_rate is required"))
        })?;
        let tx_power_dbm = config.tx_power_dbm.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from("radio.tx_power_dbm is required"))
        })?;
        let bandwidth_hz = u32::from(bandwidth_khz)
            .checked_mul(1_000)
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("radio bandwidth overflow")))?;
        Ok(Self {
            kind: config.kind,
            device,
            baud: config.baud,
            mtu: config.mtu,
            frequency_hz,
            bandwidth_hz,
            spreading_factor,
            coding_rate,
            tx_power_dbm,
        })
    }
}

/// Driver abstraction used by the radio worker (hardware or test fake).
pub trait RadioDriver: Send {
    /// Opens the modem transport.
    fn open(&mut self) -> Result<(), String>;
    /// Configures the modem and returns firmware version bytes when reported.
    fn configure(&mut self, settings: &RadioModemSettings) -> Result<Option<Vec<u8>>, String>;
    /// Sends one payload frame.
    fn send_frame(&mut self, frame: &[u8]) -> Result<(), String>;
    /// Receives one payload frame, if available.
    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, String>;
    /// Closes the modem transport.
    fn close(&mut self);
    /// Returns attachment state.
    fn status(&self) -> DriverStatus;
}

/// Hardware serial modem driver backed by `net-air-iface`.
struct HardwareRadioDriver {
    /// Underlying framed serial driver, or an initial configuration error.
    driver: Result<HardwareSerialDriver, String>,
    /// Whether `RNode` configuration handshake is required.
    rnode: bool,
}

impl HardwareRadioDriver {
    /// Creates a hardware driver for the configured settings.
    fn new(settings: &RadioModemSettings) -> Self {
        let kind = match settings.kind {
            RadioKind::Rnode => InterfaceKind::RNode,
            RadioKind::Kiss | _ => InterfaceKind::Kiss,
        };
        let driver = HardwareSerialDriver::new(
            settings.device.clone(),
            settings.baud,
            kind,
            usize::from(settings.mtu),
        )
        .map_err(|error| error.to_string());
        Self {
            driver,
            rnode: matches!(settings.kind, RadioKind::Rnode),
        }
    }

    /// Returns the open driver or the stored construction error.
    fn driver_mut(&mut self) -> Result<&mut HardwareSerialDriver, String> {
        self.driver.as_mut().map_err(|error| error.clone())
    }
}

impl RadioDriver for HardwareRadioDriver {
    fn open(&mut self) -> Result<(), String> {
        let driver = self.driver_mut()?;
        driver.open().map_err(|error| error.to_string())
    }

    fn configure(&mut self, settings: &RadioModemSettings) -> Result<Option<Vec<u8>>, String> {
        if !self.rnode {
            return Ok(None);
        }
        let rnode = RNodeRadioConfig {
            frequency_hz: settings.frequency_hz,
            bandwidth_hz: settings.bandwidth_hz,
            tx_power_dbm: settings.tx_power_dbm,
            spreading_factor: settings.spreading_factor,
            coding_rate: settings.coding_rate,
        };
        let driver = self.driver_mut()?;
        let info = driver
            .configure_rnode(&rnode)
            .map_err(|error| error.to_string())?;
        Ok(Some(info.version))
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), String> {
        let driver = self.driver_mut()?;
        driver.send_frame(frame).map_err(|error| error.to_string())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        let driver = self.driver_mut()?;
        driver.recv_frame().map_err(|error| error.to_string())
    }

    fn close(&mut self) {
        if let Ok(driver) = &mut self.driver {
            let _ignored = driver.close();
        }
    }

    fn status(&self) -> DriverStatus {
        self.driver.as_ref().map_or(
            DriverStatus::Failed("invalid radio config"),
            InterfaceDriver::status,
        )
    }
}

/// Snapshot of radio attachment and traffic counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioStatus {
    /// Whether radio is enabled in configuration.
    pub enabled: bool,
    /// Modem protocol kind.
    pub kind: String,
    /// Configured serial device.
    pub device: String,
    /// Attachment state (`attached`, `detached`, or `failed`).
    pub state: String,
    /// Whether the serial port is currently attached.
    pub attached: bool,
    /// Hexadecimal RNode firmware version bytes, when learned.
    pub firmware: Option<String>,
    /// Last attachment or I/O error.
    pub last_error: Option<String>,
    /// Frames written to the modem.
    pub tx_frames: u64,
    /// Frames received from the modem.
    pub rx_frames: u64,
    /// Failed transmit attempts.
    pub tx_errors: u64,
    /// Frames dropped because the inbound queue was full.
    pub rx_dropped: u64,
    /// Inbound frames awaiting parcel processing.
    pub rx_queue: usize,
    /// Whether this build includes the serial hardware feature.
    pub hardware_feature: bool,
}

impl RadioStatus {
    /// Renders a compact human-readable detail line for diagnostics.
    #[must_use]
    pub fn detail(&self) -> String {
        let firmware = self.firmware.as_deref().unwrap_or("unknown");
        let error = self.last_error.as_deref().unwrap_or("none");
        format!(
            "kind={} device={} state={} firmware={} tx={} rx={} tx_errors={} rx_queue={} rx_dropped={} hardware_feature={} last_error={}",
            self.kind,
            self.device,
            self.state,
            firmware,
            self.tx_frames,
            self.rx_frames,
            self.tx_errors,
            self.rx_queue,
            self.rx_dropped,
            self.hardware_feature,
            error
        )
    }
}

/// Worker commands processed in order on the radio thread.
enum Command {
    /// Send one frame and report completion synchronously.
    Send {
        /// Payload frame bytes.
        frame: Vec<u8>,
        /// Completion channel back to the caller.
        reply: Sender<Result<(), String>>,
    },
    /// Stop the worker and close the modem.
    Shutdown,
}

/// Shared state updated by the worker and read by the daemon.
struct SharedState {
    /// Current attachment state label.
    state: String,
    /// Whether the serial port is attached and configured.
    attached: bool,
    /// Firmware version bytes learned from detect.
    firmware: Option<Vec<u8>>,
    /// Most recent error string.
    last_error: Option<String>,
    /// Frames written successfully.
    tx_frames: u64,
    /// Frames received.
    rx_frames: u64,
    /// Failed transmit attempts.
    tx_errors: u64,
    /// Dropped inbound frames.
    rx_dropped: u64,
    /// Bounded inbound queue.
    rx_queue: VecDeque<Vec<u8>>,
}

/// Live external radio runtime with a dedicated serial worker thread.
pub struct RadioRuntime {
    /// Settings snapshot for status rendering.
    settings: RadioModemSettings,
    /// Shared state updated by the worker.
    shared: Arc<Mutex<SharedState>>,
    /// Worker command sender.
    commands: Sender<Command>,
    /// Worker thread handle, joined on shutdown.
    worker: Option<JoinHandle<()>>,
}

impl core::fmt::Debug for RadioRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RadioRuntime")
            .field("kind", &self.settings.kind.key())
            .field("device", &self.settings.device)
            .field("attached", &self.status().attached)
            .finish_non_exhaustive()
    }
}

impl RadioRuntime {
    /// Starts the radio worker with the hardware serial driver factory.
    ///
    /// # Errors
    ///
    /// Returns invalid-config errors or worker spawn failures.
    pub fn start_hardware(config: &RadioConfig) -> Result<Self, DaemonError> {
        let settings = RadioModemSettings::from_config(config)?;
        Self::start_with_factory(settings, |modem| Box::new(HardwareRadioDriver::new(&modem)))
    }

    /// Starts the radio worker with an injected driver factory (tests).
    ///
    /// # Errors
    ///
    /// Returns invalid-config errors or worker spawn failures.
    pub fn start_with_factory(
        settings: RadioModemSettings,
        factory: impl FnOnce(RadioModemSettings) -> Box<dyn RadioDriver> + Send + 'static,
    ) -> Result<Self, DaemonError> {
        let shared = Arc::new(Mutex::new(SharedState {
            state: String::from("detached"),
            attached: false,
            firmware: None,
            last_error: None,
            tx_frames: 0,
            rx_frames: 0,
            tx_errors: 0,
            rx_dropped: 0,
            rx_queue: VecDeque::new(),
        }));
        let worker_shared = Arc::clone(&shared);
        let (commands, receiver) = mpsc::channel::<Command>();
        let worker_settings = settings.clone();
        let worker = thread::Builder::new()
            .name(String::from("ql-radio"))
            .spawn(move || {
                radio_worker(worker_settings, factory, receiver, worker_shared);
            })
            .map_err(|error| {
                DaemonError::Operation(format!("radio worker spawn failed: {error}"))
            })?;
        Ok(Self {
            settings,
            shared,
            commands,
            worker: Some(worker),
        })
    }

    /// Returns the worker's current status snapshot.
    #[must_use]
    pub fn status(&self) -> RadioStatus {
        let guard = self
            .shared
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        RadioStatus {
            enabled: true,
            kind: self.settings.kind.key().to_string(),
            device: self.settings.device.clone(),
            state: guard.state.clone(),
            attached: guard.attached,
            firmware: guard.firmware.as_ref().map(|bytes| {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let mut rendered = String::with_capacity(bytes.len().saturating_mul(2));
                for byte in bytes {
                    let high = usize::from(byte >> 4);
                    let low = usize::from(byte & 0x0f);
                    if let (Some(first), Some(second)) = (HEX.get(high), HEX.get(low)) {
                        rendered.push(char::from(*first));
                        rendered.push(char::from(*second));
                    }
                }
                rendered
            }),
            last_error: guard.last_error.clone(),
            tx_frames: guard.tx_frames,
            rx_frames: guard.rx_frames,
            tx_errors: guard.tx_errors,
            rx_dropped: guard.rx_dropped,
            rx_queue: guard.rx_queue.len(),
            hardware_feature: cfg!(feature = "hardware"),
        }
    }

    /// Sends one payload frame through the worker and waits for completion.
    ///
    /// # Errors
    ///
    /// Returns an error when the radio is detached or the write fails.
    pub fn send_frame(&self, frame: &[u8]) -> Result<(), String> {
        let (reply, response) = mpsc::channel();
        self.commands
            .send(Command::Send {
                frame: frame.to_vec(),
                reply,
            })
            .map_err(|_| String::from("radio worker is not running"))?;
        response
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| String::from("radio transmit timed out"))?
    }

    /// Stops the radio worker and closes the modem. Idempotent.
    pub fn stop(&mut self) {
        let _ignored = self.commands.send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _joined = worker.join();
        }
    }

    /// Drains up to `max` received payload frames from the inbound queue.
    #[must_use]
    pub fn take_received(&self, max: usize) -> Vec<Vec<u8>> {
        let mut guard = self
            .shared
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut drained = Vec::new();
        for _ in 0..max {
            let Some(frame) = guard.rx_queue.pop_front() else {
                break;
            };
            drained.push(frame);
        }
        drained
    }
}

impl Drop for RadioRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Radio worker loop: attach/configure, process commands, poll inbound frames.
fn radio_worker(
    settings: RadioModemSettings,
    factory: impl FnOnce(RadioModemSettings) -> Box<dyn RadioDriver>,
    receiver: Receiver<Command>,
    shared: Arc<Mutex<SharedState>>,
) {
    let mut driver = factory(settings.clone());
    let mut next_connect = Instant::now();
    loop {
        let should_connect = {
            let guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
            !guard.attached && Instant::now() >= next_connect
        };
        if should_connect {
            let attach_result = driver
                .open()
                .and_then(|()| driver.configure(&settings).map(|firmware| (firmware,)))
                .map(|(firmware,)| firmware);
            match attach_result {
                Ok(firmware) => {
                    let mut guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard.attached = true;
                    guard.state = String::from("attached");
                    guard.firmware = firmware;
                    guard.last_error = None;
                }
                Err(error) => {
                    driver.close();
                    let mut guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                    guard.attached = false;
                    guard.state = String::from("failed");
                    guard.last_error = Some(error);
                    next_connect = Instant::now() + RECONNECT_DELAY;
                }
            }
        }
        let attached = {
            let guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.attached
        };
        let wait = if attached {
            POLL_INTERVAL
        } else {
            next_connect
                .saturating_duration_since(Instant::now())
                .min(RECONNECT_DELAY)
        };
        match receiver.recv_timeout(wait) {
            Ok(Command::Send { frame, reply }) => {
                let result = if attached {
                    driver.send_frame(&frame)
                } else {
                    let guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                    Err(format!("radio not attached (state={})", guard.state))
                };
                {
                    let mut guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                    match &result {
                        Ok(()) => guard.tx_frames = guard.tx_frames.saturating_add(1),
                        Err(error) => {
                            guard.tx_errors = guard.tx_errors.saturating_add(1);
                            guard.attached = false;
                            guard.state = String::from("failed");
                            guard.last_error = Some(error.clone());
                        }
                    }
                }
                if result.is_err() {
                    driver.close();
                    next_connect = Instant::now() + RECONNECT_DELAY;
                }
                let _ignored = reply.send(result);
            }
            Ok(Command::Shutdown) => {
                driver.close();
                let mut guard = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                guard.attached = false;
                guard.state = String::from("detached");
                return;
            }
            Err(RecvTimeoutError::Timeout) => {
                if attached {
                    match driver.recv_frame() {
                        Ok(Some(frame)) => {
                            let mut guard =
                                shared.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.rx_frames = guard.rx_frames.saturating_add(1);
                            if guard.rx_queue.len() >= MAX_RADIO_RX_QUEUE {
                                guard.rx_dropped = guard.rx_dropped.saturating_add(1);
                            } else {
                                guard.rx_queue.push_back(frame);
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            driver.close();
                            let mut guard =
                                shared.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.attached = false;
                            guard.state = String::from("failed");
                            guard.last_error = Some(error);
                            next_connect = Instant::now() + RECONNECT_DELAY;
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                driver.close();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::missing_docs_in_private_items,
        reason = "radio unit tests exercise worker lifecycle and queues with deterministic fakes"
    )]

    use super::*;

    struct FakeDriver {
        inbox: Arc<Mutex<VecDeque<Vec<u8>>>>,
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
        fail_send: bool,
        attached: bool,
    }

    impl RadioDriver for FakeDriver {
        fn open(&mut self) -> Result<(), String> {
            self.attached = true;
            Ok(())
        }

        fn configure(&mut self, _settings: &RadioModemSettings) -> Result<Option<Vec<u8>>, String> {
            Ok(Some(vec![1, 2]))
        }

        fn send_frame(&mut self, frame: &[u8]) -> Result<(), String> {
            if self.fail_send {
                return Err(String::from("fake write failure"));
            }
            self.sent.lock().unwrap().push(frame.to_vec());
            Ok(())
        }

        fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(self.inbox.lock().unwrap().pop_front())
        }

        fn close(&mut self) {
            self.attached = false;
        }

        fn status(&self) -> DriverStatus {
            if self.attached {
                DriverStatus::Attached
            } else {
                DriverStatus::Detached
            }
        }
    }

    fn settings() -> RadioModemSettings {
        RadioModemSettings {
            kind: RadioKind::Rnode,
            device: String::from("/dev/fake-radio"),
            baud: 115_200,
            mtu: 255,
            frequency_hz: 915_000_000,
            bandwidth_hz: 125_000,
            spreading_factor: 9,
            coding_rate: 5,
            tx_power_dbm: 14,
        }
    }

    fn wait_attached(runtime: &RadioRuntime) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if runtime.status().attached {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("radio worker did not attach");
    }

    #[test]
    fn worker_attaches_sends_receives_and_reports_counters() {
        let inbox = Arc::new(Mutex::new(VecDeque::new()));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let inbox_clone = Arc::clone(&inbox);
        let sent_clone = Arc::clone(&sent);
        let runtime = RadioRuntime::start_with_factory(settings(), move |_settings| {
            Box::new(FakeDriver {
                inbox: inbox_clone,
                sent: sent_clone,
                fail_send: false,
                attached: false,
            })
        })
        .unwrap();
        wait_attached(&runtime);
        let initial_status = runtime.status();
        assert_eq!(initial_status.state, "attached");
        assert_eq!(initial_status.firmware.as_deref(), Some("0102"));
        assert_eq!(initial_status.hardware_feature, cfg!(feature = "hardware"));

        runtime.send_frame(b"hello").unwrap();
        assert_eq!(sent.lock().unwrap().as_slice(), &[b"hello".to_vec()]);
        inbox.lock().unwrap().push_back(b"reply".to_vec());
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut received = Vec::new();
        while Instant::now() < deadline && received.is_empty() {
            received = runtime.take_received(4);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(received, vec![b"reply".to_vec()]);
        let final_status = runtime.status();
        assert_eq!(final_status.tx_frames, 1);
        assert_eq!(final_status.rx_frames, 1);
    }

    #[test]
    fn write_failure_marks_radio_failed_and_counts_error() {
        let runtime = RadioRuntime::start_with_factory(settings(), move |_settings| {
            Box::new(FakeDriver {
                inbox: Arc::new(Mutex::new(VecDeque::new())),
                sent: Arc::new(Mutex::new(Vec::new())),
                fail_send: true,
                attached: false,
            })
        })
        .unwrap();
        wait_attached(&runtime);
        assert!(runtime.send_frame(b"hello").is_err());
        let status = runtime.status();
        assert_eq!(status.tx_errors, 1);
        assert!(!status.attached);
        assert!(
            status
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("fake write failure"))
        );
    }
}
