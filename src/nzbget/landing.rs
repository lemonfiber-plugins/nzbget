//! Where a download given no category lands: below the data folder, beside everything else
//! that is downloaded.

use std::time::Duration;

use lemonfiber_ports::service::{Failure, Transfers};

use super::Nzbget;

const WHENEVER: &str = "where downloads land could not be read";

static FOLDERS: [Beside; 2] = [
    Beside {
        name: "DestDir",
        was: "/config/downloads/complete",
        becomes: "/data/downloads/complete",
    },
    Beside {
        name: "InterDir",
        was: "/config/downloads/incomplete",
        becomes: "/data/downloads/incomplete",
    },
];

/// A folder NZBGet has started with beside its settings, and the one below the data folder
/// it becomes.
struct Beside {
    name: &'static str,
    was: &'static str,
    becomes: &'static str,
}

impl Nzbget {
    /// Have a download given no category land below the data folder, where NZBGet still
    /// keeps it beside its settings as it started: whether nothing is left to change. A
    /// folder somebody chose stays, and nothing changes while anything is in the queue.
    ///
    /// # Errors
    ///
    /// Where NZBGet cannot be asked, or does not take the change up.
    pub async fn land_in_data(&self) -> Result<bool, Failure> {
        let _writing = self.writing.lock().await;
        let running = self.live(WHENEVER).await?;
        let owed: Vec<&Beside> = FOLDERS
            .iter()
            .filter(|one| running.get(one.name).trim_end_matches('/') == one.was)
            .collect();
        if owed.is_empty() {
            return Ok(true);
        }
        if !self.transfers().await?.is_empty() {
            return Ok(false);
        }
        let mut next = self.saved(WHENEVER).await?;
        for one in &owed {
            next.set(one.name, one.becomes);
        }
        self.reloaded(next, true, &|running| {
            owed.iter().all(|one| running.get(one.name) == one.becomes)
        })
        .await?;
        Ok(true)
    }

    /// Look at where downloads land `after` each wait, until nothing is left to change. An account
    /// NZBGet refused is not presented again for it: not until another one is held, or
    /// NZBGet took it from somebody else who asked.
    pub async fn landing(&self, after: Duration) {
        loop {
            tokio::time::sleep(after).await;
            if self.is_refused() {
                continue;
            }
            if matches!(self.land_in_data().await, Ok(true)) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
