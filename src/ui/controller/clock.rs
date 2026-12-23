use super::*;

impl AppController {
    pub fn force_quantum(self: Pin<&mut Self>, frames: u32) {
        self.send_clock_command(PwCommand::ForceQuantum { frames });
    }

    pub fn force_rate(self: Pin<&mut Self>, rate: u32) {
        self.send_clock_command(PwCommand::ForceRate { rate });
    }

    pub fn reset_xruns(self: Pin<&mut Self>) {
        self.send_clock_command(PwCommand::ResetXruns);
    }

    fn send_clock_command(self: Pin<&mut Self>, cmd: PwCommand) {
        if let Some(ref tx) = self.rust().cmd_tx {
            let _ = tx.send(cmd);
        }
        crate::wake::linger();
    }
}
