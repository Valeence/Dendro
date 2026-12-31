//! The screen of the Mac, shown by a small companion installed there. The page asks for the images
//! one by one, so that a slow PC slows the Mac down instead of piling them up.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use russh::{
    client,
    keys::{signature::Signer, PrivateKey},
    ChannelMsg, ChannelReadHalf, ChannelWriteHalf,
};
use tokio::{
    sync::{Mutex as AsyncMutex, OnceCell},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use crate::{
    packets::{Input, Packets, Picture, Quality, DELTA, HELLO, KEY, PICTURE, PULSE},
    session::{self, locked, Session},
    Result,
};

/// Without news of the page or of the Mac for that long, it is over.
const STALE: Duration = Duration::from_secs(8);
const WRITE: Duration = Duration::from_secs(2);
/// macOS can take a while to open the companion the first time.
const START: Duration = Duration::from_secs(22);

pub struct Cast {
    /// Given by the page, so that it cannot act on the one it has just replaced.
    ticket: u32,
    control: bool,
    stop: CancellationToken,
    asked: Mutex<Instant>,
    writer: OnceCell<ChannelWriteHalf<client::Msg>>,
    reader: AsyncMutex<Option<Reader>>,
}

struct Reader {
    channel: ChannelReadHalf,
    packets: Packets,
    /// The page has the last image: the Mac can send another one.
    owed: bool,
    started: bool,
}

impl Reader {
    async fn next(&mut self) -> Result<Vec<u8>> {
        loop {
            if let Some(packet) = self.packets.next()? {
                return Ok(packet);
            }
            match self.channel.wait().await {
                Some(ChannelMsg::Data { data }) => self.packets.receive(&data)?,
                // What a shell answers when there is no such program.
                Some(ChannelMsg::ExitStatus {
                    exit_status: 126 | 127,
                }) => return Err("screen-missing"),
                None | Some(ChannelMsg::Close | ChannelMsg::Failure) => return Err("screen"),
                _ => {}
            }
        }
    }

    async fn expect(&mut self, kind: u8) -> Result<Vec<u8>> {
        let mut packet = self.next().await?;
        if packet.remove(0) == kind {
            Ok(packet)
        } else {
            Err("screen")
        }
    }
}

/// Shows the companion that this PC is the one the user has let in. The other programs of the Mac
/// cannot use it to see the screen.
fn proof(key: &PrivateKey, request: &str, challenge: &[u8]) -> Result<Vec<u8>> {
    let mut message = format!("Dendro Remote screen 1\n{request}\n").into_bytes();
    message.extend_from_slice(challenge);
    let public = key.public_key().key_data().ed25519().ok_or("screen")?;
    let signature = key.try_sign(&message).map_err(|_| "screen")?;
    Ok([public.0.as_slice(), signature.as_bytes()].concat())
}

impl Cast {
    pub async fn start(
        session: &Session,
        key: &PrivateKey,
        ticket: u32,
        quality: Quality,
        control: bool,
        display: u32,
    ) -> Result<Picture> {
        let cast = Arc::new(Self {
            ticket,
            control,
            stop: session.stop.child_token(),
            asked: Mutex::new(Instant::now()),
            writer: OnceCell::new(),
            reader: AsyncMutex::new(None),
        });
        let old = locked(&session.cast).replace(cast.clone());
        if let Some(old) = old {
            old.end().await;
        }
        let picture = tokio::select! {
            biased;
            _ = cast.stop.cancelled() => Err("screen-closed"),
            opened = timeout(START, cast.open(session, key, quality, display)) => {
                opened.unwrap_or(Err("screen-slow"))
            }
        };
        match picture {
            Ok(_) => cast.watch(),
            Err(_) => cast.end().await,
        }
        picture
    }

    /// The one the page speaks of.
    pub fn of(session: &Session, ticket: u32) -> Result<Arc<Self>> {
        locked(&session.cast)
            .as_ref()
            .filter(|cast| cast.ticket == ticket && !cast.stop.is_cancelled())
            .cloned()
            .ok_or("screen-closed")
    }

    async fn open(
        &self,
        session: &Session,
        key: &PrivateKey,
        quality: Quality,
        display: u32,
    ) -> Result<Picture> {
        let access = if self.control { "control" } else { "view" };
        // Two words of ours and a number.
        let request = format!("{} {access} {display}", quality.word());
        let command = format!(
            "exec \"$HOME/Applications/Dendro Remote.app/Contents/MacOS/DendroRemote\" --relay {request}"
        );
        let mut channel = session
            .ssh
            .channel_open_session()
            .await
            .map_err(|_| "screen")?;
        channel.exec(true, command).await.map_err(|_| "screen")?;
        session::accepted(&mut channel)
            .await
            .map_err(|_| "screen")?;
        let (channel, writer) = channel.split();
        self.writer.set(writer).map_err(|_| "screen")?;
        let mut reader = Reader {
            channel,
            packets: Packets::default(),
            owed: false,
            started: false,
        };
        let challenge = reader.expect(HELLO).await?;
        self.send(proof(key, &request, &challenge)?).await?;
        let picture = Picture::parse(&reader.expect(PICTURE).await?, quality)?;
        *self.reader.lock().await = Some(reader);
        Ok(picture)
    }

    async fn send(&self, bytes: Vec<u8>) -> Result<()> {
        let writer = self.writer.get().ok_or("screen-closed")?;
        timeout(WRITE, writer.data_bytes(bytes))
            .await
            .map_err(|_| "screen-slow")?
            .map_err(|_| "screen")
    }

    /// The page can vanish without a word, and the Mac must not stay watched.
    fn watch(self: &Arc<Self>) {
        *locked(&self.asked) = Instant::now();
        let cast = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cast.stop.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
                if locked(&cast.asked).elapsed() > STALE {
                    return cast.end().await;
                }
            }
        });
    }

    /// The next image, after its kind.
    pub async fn next(&self) -> Result<Vec<u8>> {
        let image = tokio::select! {
            biased;
            _ = self.stop.cancelled() => Err("screen-closed"),
            image = self.image() => image,
        };
        if image.is_err() {
            self.end().await;
        }
        image
    }

    async fn image(&self) -> Result<Vec<u8>> {
        let mut reader = self.reader.lock().await;
        let reader = reader.as_mut().ok_or("screen-closed")?;
        if std::mem::take(&mut reader.owed) {
            self.send(b"ack\n".to_vec()).await?;
        }
        loop {
            // A still screen sends nothing but its pulse.
            *locked(&self.asked) = Instant::now();
            let packet = timeout(STALE, reader.next())
                .await
                .map_err(|_| "screen-slow")??;
            match packet[0] {
                PULSE => self.send(b"ping\n".to_vec()).await?,
                KEY | DELTA if reader.started || packet[0] == KEY => {
                    reader.started = true;
                    reader.owed = true;
                    return Ok(packet);
                }
                _ => return Err("screen"),
            }
        }
    }

    pub async fn input(&self, inputs: &[Input]) -> Result<()> {
        if !self.control {
            return Err("screen");
        }
        self.send(Input::lines(inputs)?).await
    }

    pub async fn end(&self) {
        self.stop.cancel();
        if let Some(writer) = self.writer.get() {
            let _ = timeout(Duration::from_millis(500), async {
                let _ = writer.data_bytes(b"stop\n".to_vec()).await;
                let _ = writer.eof().await;
                let _ = writer.close().await;
            })
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The companion has the same one in its tests.
    #[test]
    fn the_proof_is_the_one_the_mac_checks() {
        use russh::keys::ssh_key::private::Ed25519Keypair;
        let key = PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]));
        let proof = proof(&key, "sharp control 3", &[9; 32]).unwrap();
        let text: String = proof.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            text,
            concat!(
                "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c",
                "95e089f9120086988d988ea96f5a46865c9c6ee264fafeabd85deac1b06ea3a6",
                "1e3f288c2347d9ca23c4b493db7374a35ae3d3ff061943a4df8ecf2805961b09"
            )
        );
    }
}
