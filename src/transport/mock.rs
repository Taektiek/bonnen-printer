use crate::protocol::status::PrinterStatus;

use super::{PrinterTransport, TransportError};

/// Virtual SP300 transport for full testing without physical hardware connected.
#[derive(Debug, Clone)]
pub struct MockTransport {
    pub simulated_status: PrinterStatus,
    pub last_sent: Vec<u8>,
    pub total_bytes_sent: usize,
    pub job_count: usize,
    pub log: Vec<String>,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self {
            simulated_status: PrinterStatus::default(),
            last_sent: Vec::new(),
            total_bytes_sent: 0,
            job_count: 0,
            log: vec!["Virtuele Star SP300 gestart (testmodus).".into()],
        }
    }
}

impl MockTransport {
    pub fn push_log(&mut self, msg: impl Into<String>) {
        self.log.push(msg.into());
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }
}

impl PrinterTransport for MockTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
        if self.simulated_status.paper_empty {
            self.push_log("Fout: afdrukken geweigerd — papier is op.");
            return Err(TransportError::PrinterError("Papier is op (gesimuleerd).".into()));
        }
        if self.simulated_status.mechanical_error {
            self.push_log("Fout: afdrukken geweigerd — mechanische fout / klep open.");
            return Err(TransportError::PrinterError(
                "Mechanische fout of frontklep open (gesimuleerd).".into(),
            ));
        }

        self.last_sent = data.to_vec();
        self.total_bytes_sent += data.len();
        self.job_count += 1;
        self.push_log(format!(
            "Opdracht #{}: {} bytes verzonden naar virtuele SP300.",
            self.job_count,
            data.len()
        ));
        Ok(())
    }

    fn query_status(&mut self) -> Result<PrinterStatus, TransportError> {
        Ok(self.simulated_status)
    }

    fn name(&self) -> String {
        "Virtuele SP300 (Testmodus)".into()
    }

    fn is_virtual(&self) -> bool {
        true
    }
}
