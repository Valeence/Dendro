//! Reads from the web. The addresses are all in the program, and none comes from the page.

use std::time::Duration;

use reqwest::{redirect, Client};
use tauri::async_runtime::block_on;

/// `None` when the answer is larger than what was expected.
pub async fn fetch(address: &str, largest: usize) -> reqwest::Result<Option<Vec<u8>>> {
    let client = Client::builder()
        .user_agent("Dendro")
        .https_only(true)
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()?;
    let mut answer = client.get(address).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        if bytes.len() + chunk.len() > largest {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

/// The same, for a thread that can wait.
pub fn read(address: &str, largest: usize) -> Option<Vec<u8>> {
    block_on(fetch(address, largest)).ok().flatten()
}
