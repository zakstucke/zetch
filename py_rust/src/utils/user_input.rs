use tokio::{
    io::{AsyncBufReadExt, BufReader},
    signal,
    sync::mpsc,
};

use crate::prelude::*;

struct InteractiveStdin {
    chan: mpsc::Receiver<std::io::Result<String>>,
}

impl InteractiveStdin {
    async fn new() -> Self {
        let (send, recv) = mpsc::channel(16);
        tokio::spawn(async move {
            let stdin = BufReader::new(tokio::io::stdin());
            let mut lines = stdin.lines();
            while let Some(line) = lines.next_line().await.transpose() {
                if send.send(line).await.is_err() {
                    return;
                }
            }
        });
        InteractiveStdin { chan: recv }
    }

    /// Get the next line from stdin.
    ///
    /// Returns `Ok(None)` if stdin has been closed.
    ///
    /// This method is cancel safe.
    async fn next_line(&mut self) -> std::io::Result<Option<String>> {
        self.chan.recv().await.transpose()
    }
}

pub async fn confirm(prompt: &str) -> Result<bool, Report<Zerr>> {
    loop {
        println!("\n{prompt} Enter 'y' to confirm, 'n' to decline.");

        let shutdown = signal::ctrl_c();
        let mut stdin = InteractiveStdin::new().await;

        tokio::select! {
            _ = shutdown => {
                break Ok(false);
            }

            res = stdin.next_line() => {
                if let Some(line) = res.context(Zerr::InternalError)? {
                    match line.as_str() {
                        "y" | "Y" | "yes" | "Yes" | "YES" => break Ok::<_, rootcause::Report<Zerr>>(true),
                        "n" | "N" | "no" | "No" | "NO" => break Ok(false),
                        _ => {
                            continue;
                        }
                    }
                } else {
                    break Ok(false);
                }
            }
        }
    }
}
