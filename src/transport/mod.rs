pub mod mock;
pub mod serial;

use thiserror::Error;

use crate::protocol::status::PrinterStatus;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("Verbindingsfout: {0}")]
    ConnectionFailed(String),
    #[error("I/O-fout: {0}")]
    Io(String),
    #[error("Printerfout: {0}")]
    PrinterError(String),
    #[error("Time-out bij wachten op antwoord van printer.")]
    Timeout,
}

/// Pluggable printer transport trait (Serial RS-232C, Virtual Mock, future Parallel/TCP/CUPS).
pub trait PrinterTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError>;
    fn query_status(&mut self) -> Result<PrinterStatus, TransportError>;
    fn name(&self) -> String;
    fn is_virtual(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::PrinterTransport;
    use super::mock::MockTransport;

    #[test]
    fn test_mock_transport_sends_and_simulates_errors() {
        let mut mock = MockTransport::default();
        assert!(mock.is_virtual());
        assert!(mock.send(b"Test\n").is_ok());
        assert_eq!(mock.total_bytes_sent, 5);
        assert_eq!(mock.job_count, 1);

        mock.simulated_status.paper_empty = true;
        assert!(mock.send(b"Fail\n").is_err());
        let st = mock.query_status().unwrap();
        assert!(st.paper_empty);
    }
}
