use tokio::sync::watch;

/// Tells a release window to stop early: on Ctrl-C, or on demand in tests.
///
/// Once listening, Ctrl-C no longer ends the process, so the window can
/// always delete its secret before it exits.
pub struct Interrupt {
    received: watch::Receiver<bool>,
}

impl Interrupt {
    /// Listens for Ctrl-C from now on.
    pub fn on_ctrl_c() -> Self {
        let (sender, interrupt) = Self::manual();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!(" ⚠️  Interrupted: stopping and deleting the secret…");
                let _ = sender.send(true);
            }
        });
        interrupt
    }

    /// An interrupt triggered by sending `true` on the returned sender.
    pub fn manual() -> (watch::Sender<bool>, Self) {
        let (sender, received) = watch::channel(false);
        (sender, Self { received })
    }

    /// Resolves once the interrupt has been triggered; never otherwise.
    pub async fn received(&mut self) {
        if self.received.wait_for(|received| *received).await.is_err() {
            // The sender is gone without triggering: nothing can interrupt.
            std::future::pending::<()>().await;
        }
    }
}
