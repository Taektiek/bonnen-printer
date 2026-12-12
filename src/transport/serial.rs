use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::protocol::status::PrinterStatus;

use super::{PrinterTransport, TransportError};

/// Supported baud rates on the Star SP300 (Manual p. 7).
pub const SUPPORTED_BAUD_RATES: [u32; 8] = [150, 300, 600, 1200, 2400, 4800, 9600, 19200];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DataBits {
    Seven,
    #[default]
    Eight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Parity {
    #[default]
    None,
    Odd,
    Even,
}

impl Parity {
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::None => "Geen",
            Self::Odd => "Oneven",
            Self::Even => "Even",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StopBits {
    #[default]
    One,
    Two,
}

/// Flow control / data protocol modes from Manual Section 2-6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FlowControl {
    None,
    /// DIP SW3-5 ON: Hardware DTR/CTS handshake (default factory setting).
    #[default]
    DtrHardware,
    /// DIP SW3-5 OFF: Software X-ON (0x11) / X-OFF (0x13).
    XonXoff,
    /// Section 2-6-3: STX-ETX block protocol with horizontal XOR parity check.
    StxEtx,
}

impl FlowControl {
    pub const ALL: [FlowControl; 4] = [
        Self::None,
        Self::DtrHardware,
        Self::XonXoff,
        Self::StxEtx,
    ];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::None => "Geen",
            Self::DtrHardware => "DTR / Hardware (DIP 3-5 AAN)",
            Self::XonXoff => "X-ON / X-OFF (DIP 3-5 UIT)",
            Self::StxEtx => "STX-ETX blokmodus (pariteitscontrole)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialConfig {
    pub port: String,
    pub baud_rate: u32,
    pub data_bits: DataBits,
    pub parity: Parity,
    pub stop_bits: StopBits,
    pub flow_control: FlowControl,
    pub timeout_ms: u64,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            port: "/dev/ttyUSB0".into(),
            baud_rate: 9600,
            data_bits: DataBits::Eight,
            parity: Parity::None,
            stop_bits: StopBits::One,
            flow_control: FlowControl::DtrHardware,
            timeout_ms: 1500,
        }
    }
}

/// Discover available Linux serial device paths (`/dev/ttyUSB*`, `/dev/ttyACM*`, `/dev/ttyS*`).
pub fn list_serial_ports() -> Vec<String> {
    let mut ports = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/dev") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("ttyUSB") || name.starts_with("ttyACM") {
                ports.push(format!("/dev/{name}"));
            }
        }
    }
    ports.sort();
    // Always offer ttyS0 if present on the system
    if Path::new("/dev/ttyS0").exists() && !ports.iter().any(|p| p == "/dev/ttyS0") {
        ports.push("/dev/ttyS0".into());
    }
    ports
}

/// POSIX/Linux RS-232C serial transport for the Star SP300.
pub struct SerialTransport {
    config: SerialConfig,
    file: File,
}

impl SerialTransport {
    pub fn open(config: SerialConfig) -> Result<Self, TransportError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&config.port)
            .map_err(|e| {
                TransportError::ConnectionFailed(format!(
                    "Kan seriële poort '{}' niet openen: {}",
                    config.port, e
                ))
            })?;

        configure_termios(file.as_raw_fd(), &config)?;

        Ok(Self { config, file })
    }

    fn read_byte_timeout(&mut self, timeout: Duration) -> Result<u8, TransportError> {
        let deadline = Instant::now() + timeout;
        let mut buf = [0u8; 1];
        loop {
            match self.file.read(&mut buf) {
                Ok(1) => return Ok(buf[0]),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(TransportError::Io(e.to_string())),
            }
            if Instant::now() >= deadline {
                return Err(TransportError::Timeout);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// STX-ETX block transmission (Manual pp. 19-21).
    fn send_stx_etx(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let timeout = Duration::from_millis(self.config.timeout_ms);
        let odd_parity = self.config.parity == Parity::Odd;

        for chunk in data.chunks(256) {
            let mut attempts = 0;
            loop {
                attempts += 1;
                if attempts > 3 {
                    return Err(TransportError::PrinterError(
                        "STX-ETX verzending mislukt na 3 pogingen.".into(),
                    ));
                }

                // Wait for empty buffer via <ENQ>
                let st = self.query_status()?;
                if st.has_error() {
                    return Err(TransportError::PrinterError(st.summary_nl()));
                }
                if !st.buffer_empty {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }

                // Send <STX> + chunk
                self.file
                    .write_all(&[0x02])
                    .and_then(|_| self.file.write_all(chunk))
                    .and_then(|_| self.file.flush())
                    .map_err(|e| TransportError::Io(e.to_string()))?;

                let mut test_byte: u8 = if odd_parity { 0xFF } else { 0x00 };
                for &b in chunk {
                    test_byte ^= b;
                }

                // Request status + check byte via <ENQ>
                self.file
                    .write_all(&[0x05])
                    .and_then(|_| self.file.flush())
                    .map_err(|e| TransportError::Io(e.to_string()))?;

                let status_byte = self.read_byte_timeout(timeout)?;
                let check_byte = self.read_byte_timeout(timeout)?;
                let st_after = PrinterStatus::from_byte(status_byte);

                if !st_after.has_error() && check_byte == test_byte {
                    // Commit block with <ETX>
                    self.file
                        .write_all(&[0x03])
                        .and_then(|_| self.file.flush())
                        .map_err(|e| TransportError::Io(e.to_string()))?;
                    break;
                } else {
                    // Abort block with <CAN> and retry
                    let _ = self.file.write_all(&[0x18]);
                    let _ = self.file.flush();
                }
            }
        }
        Ok(())
    }
}

impl PrinterTransport for SerialTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
        if self.config.flow_control == FlowControl::StxEtx {
            return self.send_stx_etx(data);
        }

        // Write in small chunks so hardware/software flow control drains smoothly
        for chunk in data.chunks(128) {
            self.file
                .write_all(chunk)
                .map_err(|e| TransportError::Io(e.to_string()))?;
            self.file
                .flush()
                .map_err(|e| TransportError::Io(e.to_string()))?;
        }
        Ok(())
    }

    fn query_status(&mut self) -> Result<PrinterStatus, TransportError> {
        self.file
            .write_all(&[0x05])
            .and_then(|_| self.file.flush())
            .map_err(|e| TransportError::Io(e.to_string()))?;
        let byte = self.read_byte_timeout(Duration::from_millis(self.config.timeout_ms))?;
        Ok(PrinterStatus::from_byte(byte))
    }

    fn name(&self) -> String {
        format!("Serieel {} ({} bps)", self.config.port, self.config.baud_rate)
    }

    fn is_virtual(&self) -> bool {
        false
    }
}

fn baud_to_speed(baud: u32) -> Result<libc::speed_t, TransportError> {
    match baud {
        150 => Ok(libc::B150),
        300 => Ok(libc::B300),
        600 => Ok(libc::B600),
        1200 => Ok(libc::B1200),
        2400 => Ok(libc::B2400),
        4800 => Ok(libc::B4800),
        9600 => Ok(libc::B9600),
        19200 => Ok(libc::B19200),
        _ => Err(TransportError::ConnectionFailed(format!(
            "Niet-ondersteunde baudrate: {baud}"
        ))),
    }
}

fn configure_termios(fd: libc::c_int, cfg: &SerialConfig) -> Result<(), TransportError> {
    let speed = baud_to_speed(cfg.baud_rate)?;
    // SAFETY: Standard POSIX termios calls on a valid file descriptor.
    unsafe {
        let mut tio: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut tio) != 0 {
            return Err(TransportError::ConnectionFailed(
                "Kan termios-instellingen niet uitlezen (is dit een seriële poort?).".into(),
            ));
        }

        libc::cfmakeraw(&mut tio);
        libc::cfsetispeed(&mut tio, speed);
        libc::cfsetospeed(&mut tio, speed);

        // Data bits
        tio.c_cflag &= !libc::CSIZE;
        tio.c_cflag |= match cfg.data_bits {
            DataBits::Seven => libc::CS7,
            DataBits::Eight => libc::CS8,
        };

        // Parity
        match cfg.parity {
            Parity::None => {
                tio.c_cflag &= !(libc::PARENB | libc::PARODD);
            }
            Parity::Even => {
                tio.c_cflag |= libc::PARENB;
                tio.c_cflag &= !libc::PARODD;
            }
            Parity::Odd => {
                tio.c_cflag |= libc::PARENB | libc::PARODD;
            }
        }

        // Stop bits
        match cfg.stop_bits {
            StopBits::One => tio.c_cflag &= !libc::CSTOPB,
            StopBits::Two => tio.c_cflag |= libc::CSTOPB,
        }

        // Flow control
        tio.c_cflag &= !libc::CRTSCTS;
        tio.c_iflag &= !(libc::IXON | libc::IXOFF | libc::IXANY);
        match cfg.flow_control {
            FlowControl::DtrHardware => {
                tio.c_cflag |= libc::CRTSCTS;
            }
            FlowControl::XonXoff => {
                tio.c_iflag |= libc::IXON | libc::IXOFF;
            }
            FlowControl::None | FlowControl::StxEtx => {}
        }

        tio.c_cflag |= libc::CREAD | libc::CLOCAL;
        // Non-blocking read with 100ms VTIME
        tio.c_cc[libc::VMIN] = 0;
        tio.c_cc[libc::VTIME] = 1;

        if libc::tcsetattr(fd, libc::TCSANOW, &tio) != 0 {
            return Err(TransportError::ConnectionFailed(
                "Kan termios-instellingen niet toepassen.".into(),
            ));
        }
    }
    Ok(())
}
