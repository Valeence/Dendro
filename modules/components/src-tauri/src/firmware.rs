//! What the page does with the BIOS: it looks for its latest version, prepares the file that
//! updates it, and restarts the PC into it.

use std::time::Duration;

use reqwest::{redirect, Client};
use serde::Serialize;
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, State as Managed};

use crate::bios::{self, Release, Standing};
use crate::keeper::{owner, Keeper, Problem};
use crate::places::{self, Place};
use crate::transaction::Status;
use crate::{games, launch, parts};

#[derive(Serialize)]
pub struct Published {
    version: String,
    date: String,
    standing: Standing,
}

/// The addresses are all in `bios`, and nothing about this PC is sent.
async fn fetch(address: &str, largest: usize) -> reqwest::Result<Option<Vec<u8>>> {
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

async fn latest() -> Result<Release, Problem> {
    let catalogue = fetch(bios::CATALOGUE, bios::LARGEST_CATALOGUE).await;
    let catalogue = catalogue.map_err(|_| Problem::Offline)?;
    catalogue
        .and_then(|bytes| bios::latest(&bytes))
        .ok_or(Problem::Catalogue)
}

/// The version of the BIOS, on the board Dendro can look up.
fn installed() -> Result<String, Problem> {
    let board = parts::board();
    board
        .updates
        .then_some(board.bios)
        .ok_or(Problem::Catalogue)
}

#[tauri::command]
pub async fn components_bios_search() -> Result<Published, Problem> {
    let installed = installed()?;
    let release = latest().await?;
    Ok(Published {
        standing: bios::standing(&release.version, &installed),
        version: release.version,
        date: release.date,
    })
}

#[tauri::command(async)]
pub fn components_bios_places() -> Vec<Place> {
    places::all()
}

/// Downloads a version and copies it to a drive. `version` is the one the user saw.
#[tauri::command]
pub async fn components_bios_prepare(version: String, letter: char) -> Result<(), Problem> {
    let installed = installed()?;
    let release = latest().await?;
    if release.version != version || bios::standing(&version, &installed) != Standing::Newer {
        return Err(Problem::Outdated);
    }
    let archive = fetch(&release.address(), bios::LARGEST_ARCHIVE).await;
    let archive = archive.map_err(|_| Problem::Offline)?;
    spawn_blocking(move || {
        let image = archive
            .and_then(|archive| release.image(&archive))
            .ok_or(Problem::Damaged)?;
        places::all()
            .iter()
            .find(|place| place.letter == letter)
            .ok_or(Problem::Gone)?
            .write(&release.file(), &image)
    })
    .await
    .map_err(|_| Problem::Copy)?
}

/// Windows asks the programs to close, and lets those with unsaved work say no.
#[tauri::command(async)]
pub fn components_bios_restart(app: AppHandle, keeper: Managed<Keeper>) -> Result<(), Problem> {
    if !keeper.is_idle() {
        return Err(Problem::Busy);
    }
    if games::running() {
        return Err(Problem::Game);
    }
    launch::restart_into_bios(owner(&app)).map_err(|status| match status {
        Status::Declined => Problem::Declined,
        _ => Problem::Restart,
    })
}
