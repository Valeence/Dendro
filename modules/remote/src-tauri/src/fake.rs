//! A Mac made of nothing, on the other end of a pipe in memory. It answers what the module asks.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use russh::{
    keys::{HashAlg, PrivateKey},
    server::{self, Auth, ChannelOpenHandle, Msg, VerifiedPublicKey},
    Channel, ChannelId,
};
use tokio::io::DuplexStream;
use zeroize::Zeroizing;

use crate::{
    identity, monitor,
    power::{self, Action},
    session::{self, locked, Session},
    terminal::Shell,
    Result,
};

const USER: &str = "marie";
const PASSWORD: &str = "a password";

#[derive(Clone, Default)]
pub struct Mac {
    seed: u8,
    /// The lines of its `authorized_keys`.
    keys: Arc<Mutex<Vec<String>>>,
    /// What was run, with what was given to it.
    ran: Arc<Mutex<Vec<(String, String)>>>,
    channels: Arc<Mutex<HashMap<ChannelId, Channel<Msg>>>>,
    running: HashMap<ChannelId, (String, Vec<u8>)>,
    /// What the companion does, when it is installed.
    companion: Option<screen::Companion>,
    #[cfg(target_os = "macos")]
    folder: Option<std::path::PathBuf>,
}

fn seed(byte: u8) -> PrivateKey {
    identity::key(&[byte; 32]).unwrap()
}

impl Mac {
    fn fingerprint(&self) -> String {
        let key = seed(self.seed);
        key.public_key().fingerprint(HashAlg::Sha256).to_string()
    }

    fn knows(self, key: &PrivateKey) -> Self {
        locked(&self.keys).push(identity::entry(key).unwrap());
        self
    }

    pub async fn answer(&self) -> DuplexStream {
        let (here, there) = tokio::io::duplex(64 * 1024);
        let mut config = server::Config::default();
        config.keys = vec![seed(self.seed)];
        config.auth_rejection_time = Duration::from_millis(1);
        let mac = self.clone();
        // It waits for the first words of this PC.
        tokio::spawn(async move {
            if let Ok(session) = server::run_stream(Arc::new(config), there, mac).await {
                let _ = session.await;
            }
        });
        here
    }

    /// A session with a key that is let in.
    pub async fn session(self) -> Session {
        let key = seed(7);
        let mac = self.knows(&key);
        let mut ssh = session::connect(mac.answer().await, &mac.fingerprint())
            .await
            .unwrap();
        session::login(&mut ssh, USER, key).await.unwrap();
        Session::new(ssh, false)
    }

    #[cfg(target_os = "macos")]
    pub fn with_files(folder: &std::path::Path) -> Self {
        Self {
            folder: Some(folder.into()),
            ..Self::default()
        }
    }

    fn run(&self, command: &str, input: &str) -> (u32, &'static str) {
        locked(&self.ran).push((command.into(), input.into()));
        if command == "/bin/sh -s" {
            if let Some(entry) = input.lines().next().and_then(|line| {
                line.strip_prefix("entry='")
                    .and_then(|line| line.strip_suffix('\''))
            }) {
                locked(&self.keys).push(entry.into());
                return (0, "");
            }
            return (0, monitor::tests::SAID);
        }
        let allowed = !command.contains("sudo") || input == format!("{PASSWORD}\n");
        (u32::from(!allowed), "")
    }
}

impl server::Handler for Mac {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let key = key.public_key.to_openssh().unwrap();
        let known = locked(&self.keys).iter().any(|line| line.contains(&key));
        Ok(if user == USER && known {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == USER && password == PASSWORD {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        locked(&self.channels).insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        assert_eq!(term, "xterm-256color");
        session.channel_success(channel)
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, "marie@mac ~ % ")
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        columns: u32,
        rows: u32,
        _: u32,
        _: u32,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, format!("\r\n{columns}x{rows}"))
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8(command.into()).unwrap();
        if let Some((_, request)) = command.split_once(" --relay ") {
            session.channel_success(channel)?;
            let Some(companion) = self.companion.clone() else {
                session.exit_status_request(channel, 127)?;
                return session.close(channel);
            };
            let channel = locked(&self.channels).remove(&channel).unwrap();
            tokio::spawn(companion.answer(channel.into_stream(), request.into()));
            return Ok(());
        }
        self.running.insert(channel, (command, Vec::new()));
        session.channel_success(channel)
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        match self.running.get_mut(&channel) {
            Some((_, input)) => input.extend_from_slice(data),
            // The terminal repeats what is typed, and leaves with Ctrl+D.
            None if data == b"\x04" => session.close(channel)?,
            #[cfg(target_os = "macos")]
            None if self.folder.is_some() => {}
            None if self.companion.is_some() => {}
            None => session.data(channel, data.to_vec())?,
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if let Some((command, input)) = self.running.remove(&channel) {
            let (status, said) = self.run(&command, &String::from_utf8(input).unwrap());
            session.data(channel, said)?;
            session.exit_status_request(channel, status)?;
            session.close(channel)?;
        }
        Ok(())
    }

    /// The real one of macOS, kept to an empty folder.
    #[cfg(target_os = "macos")]
    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        use std::process::Stdio;
        let Some(folder) = self.folder.as_ref().filter(|_| name == "sftp") else {
            return session.channel_failure(channel);
        };
        let mut stream = locked(&self.channels)
            .remove(&channel)
            .unwrap()
            .into_stream();
        let mut program = tokio::process::Command::new("/usr/libexec/sftp-server")
            .arg("-d")
            .arg(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        tokio::spawn(async move {
            let mut pipes = tokio::io::join(
                program.stdout.take().unwrap(),
                program.stdin.take().unwrap(),
            );
            let _ = tokio::io::copy_bidirectional(&mut stream, &mut pipes).await;
            drop(pipes);
            let _ = program.wait().await;
        });
        session.channel_success(channel)
    }
}

#[tokio::test]
async fn the_first_connection() {
    let mac = Mac::default();
    let seen = session::probe(mac.answer().await).await.unwrap();
    assert_eq!(seen, mac.fingerprint());
    assert!(identity::is_fingerprint(&seen));

    // The Mac does not know this PC yet.
    let key = seed(7);
    let mut ssh = session::connect(mac.answer().await, &seen).await.unwrap();
    assert_eq!(
        session::login(&mut ssh, USER, key.clone()).await,
        Err("key")
    );

    // Its password leaves the key there.
    let mut ssh = session::connect(mac.answer().await, &seen).await.unwrap();
    let wrong = Zeroizing::new("wrong".into());
    assert_eq!(
        session::login_with_password(&mut ssh, USER, wrong).await,
        Err("password")
    );
    let mut ssh = session::connect(mac.answer().await, &seen).await.unwrap();
    session::login_with_password(&mut ssh, USER, Zeroizing::new(PASSWORD.into()))
        .await
        .unwrap();
    session::script(&ssh, &identity::authorize(&identity::entry(&key).unwrap()))
        .await
        .unwrap();

    let mut ssh = session::connect(mac.answer().await, &seen).await.unwrap();
    session::login(&mut ssh, USER, key).await.unwrap();
    assert_eq!(monitor::read(&ssh).await.unwrap().name, "Mac de test");
}

#[tokio::test]
async fn another_computer_gets_nothing() {
    let mac = Mac::default();
    let other = Mac {
        seed: 9,
        ..Mac::default()
    };
    let result = session::connect(other.answer().await, &mac.fingerprint()).await;
    assert_eq!(result.err(), Some("changed"));

    // Something that is not SSH at all.
    let (here, mut there) = tokio::io::duplex(1024);
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        let _ = there.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
    });
    assert_eq!(session::probe(here).await, Err("ssh"));
}

#[tokio::test]
async fn power_needs_the_right_password() {
    let mac = Mac::default();
    let ran = mac.ran.clone();
    let session = mac.session().await;
    let ask =
        |action, password: &str| power::ask(&session, action, Zeroizing::new(password.into()));
    assert_eq!(ask(Action::Sleep, "").await, Ok(()));
    assert_eq!(ask(Action::Restart, PASSWORD).await, Ok(()));
    assert_eq!(ask(Action::Stop, "wrong").await, Err("power-password"));
    assert_eq!(ask(Action::Stop, "").await, Err("power-password"));
    let ran = locked(&ran);
    assert_eq!(ran.len(), 3);
    // Nothing of it is ever in the command, which other programs of the Mac can see.
    assert!(ran.iter().all(|(command, _)| !command.contains(PASSWORD)));
}

#[tokio::test]
async fn the_terminal_repeats_what_is_typed() {
    let session = Mac::default().session().await;
    let shell = Shell::open(&session, 80, 24).await.unwrap();
    let mut screen = String::new();
    let mut seen = 0;
    shell.write("ls\r\n".into()).await.unwrap();
    while !screen.contains("% ls") {
        let frame = shell.read(seen).await.unwrap();
        seen = frame.version;
        screen.push_str(&serde_json::to_string(&frame).unwrap());
    }
    shell.resize(100, 30).await.unwrap();
    while !screen.contains("100x30") {
        let frame = shell.read(seen).await.unwrap();
        seen = frame.version;
        screen.push_str(&serde_json::to_string(&frame).unwrap());
    }
    // The page came back, and must have everything that changes from now on.
    let (left, back) = tokio::join!(shell.read(u64::MAX), shell.read(0));
    assert_eq!(left, None);
    assert_eq!(back.unwrap().lines.len(), 30);
    shell.write("\x04".into()).await.unwrap();
    while let Some(frame) = shell.read(seen).await {
        seen = frame.version;
    }
    assert!(session.is_open());
    session.end().await;
    session.closed().await;
    assert!(!session.is_open());
}

#[cfg(target_os = "macos")]
mod files {
    use std::fs;

    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::files::{self, Conflict, Transfer};

    #[tokio::test]
    async fn browsing_and_tidying() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.txt"), "hello").unwrap();
        fs::write(folder.path().join("b\nc"), "").unwrap();
        fs::create_dir(folder.path().join("Photos")).unwrap();
        std::os::unix::fs::symlink("Photos", folder.path().join("link")).unwrap();
        let session = Mac::with_files(folder.path()).session().await;
        let sftp = session.files().await.unwrap();

        let list = files::list(sftp, "").await.unwrap();
        let here = list.path.as_str();
        assert_eq!((list.entries.len(), list.hidden), (3, 1));
        for entry in &list.entries {
            assert_eq!(entry.folder, entry.name != "a.txt", "{}", entry.name);
        }
        files::make_folder(sftp, here, "New").await.unwrap();
        assert_eq!(files::make_folder(sftp, here, "New").await, Err("exists"));
        assert_eq!(
            files::rename(sftp, here, "New", "a.txt").await,
            Err("exists")
        );
        files::rename(sftp, here, "New", "new").await.unwrap();
        assert_eq!(files::rename(sftp, here, "new", "../x").await, Err("name"));
        fs::write(folder.path().join("Photos/one"), "").unwrap();
        assert_eq!(files::delete(sftp, here, "Photos").await, Err("not-empty"));
        // The link goes, not what it leads to.
        files::delete(sftp, here, "link").await.unwrap();
        files::delete(sftp, here, "new").await.unwrap();
        assert!(folder.path().join("Photos/one").exists());
        assert_eq!(files::delete(sftp, here, "new").await, Err("missing"));
        assert_eq!(files::list(sftp, "/nowhere").await.err(), Some("missing"));
    }

    #[tokio::test]
    async fn sending_never_replaces_without_being_told() {
        let (there, here) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = here.path().join("été.txt");
        fs::write(&file, "new").unwrap();
        let session = Mac::with_files(there.path()).session().await;
        let sftp = session.files().await.unwrap();
        let folder = files::list(sftp, "").await.unwrap().path;
        let stop = CancellationToken::new();
        let send = |conflict| files::send(sftp, &folder, &file, conflict, &stop, &|_, _| {});

        assert!(!files::offer(sftp, &folder, &[file.clone()]).await.unwrap()[0].taken);
        assert_eq!(send(Conflict::Refuse).await.unwrap(), "été.txt");
        assert!(files::offer(sftp, &folder, &[file.clone()]).await.unwrap()[0].taken);
        fs::write(&file, "newer").unwrap();
        assert_eq!(send(Conflict::Refuse).await, Err("exists"));
        assert_eq!(send(Conflict::Both).await.unwrap(), "été 2.txt");
        assert_eq!(
            fs::read_to_string(there.path().join("été.txt")).unwrap(),
            "new"
        );
        assert_eq!(send(Conflict::Replace).await.unwrap(), "été.txt");
        assert_eq!(
            fs::read_to_string(there.path().join("été.txt")).unwrap(),
            "newer"
        );
        fs::remove_file(there.path().join("été.txt")).unwrap();
        fs::create_dir(there.path().join("été.txt")).unwrap();
        assert_eq!(send(Conflict::Replace).await, Err("exists"));
        assert_eq!(fs::read_dir(there.path()).unwrap().count(), 2);
        let folder_here = [here.path().to_path_buf()];
        assert_eq!(
            files::offer(sftp, &folder, &folder_here).await,
            Err("folders")
        );
    }

    #[tokio::test]
    async fn a_large_file_goes_both_ways_and_can_be_stopped() {
        let (there, here) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let bytes: Vec<u8> = (0..3_000_000_u32).map(|n| (n * 7 / 5) as u8).collect();
        let file = here.path().join("film.mov");
        fs::write(&file, &bytes).unwrap();
        let session = Mac::with_files(there.path()).session().await;
        let sftp = session.files().await.unwrap();
        let folder = files::list(sftp, "").await.unwrap().path;

        let transfer = Transfer::start(&session).unwrap();
        assert!(Transfer::start(&session).is_err());
        let stop = &transfer.stop;
        files::send(sftp, &folder, &file, Conflict::Refuse, stop, &|_, _| {})
            .await
            .unwrap();
        assert!(fs::read(there.path().join("film.mov")).unwrap() == bytes);
        let back = here.path().join("back.mov");
        files::receive(sftp, &folder, "film.mov", &back, stop, &|_, _| {})
            .await
            .unwrap();
        assert!(fs::read(&back).unwrap() == bytes);

        fs::write(&back, "kept").unwrap();
        let halfway = |_, _| stop.cancel();
        let result = files::receive(sftp, &folder, "film.mov", &back, stop, &halfway).await;
        assert_eq!(result, Err("cancelled"));
        let result = files::send(sftp, &folder, &file, Conflict::Both, stop, &halfway).await;
        assert_eq!(result, Err("cancelled"));
        assert_eq!(fs::read_to_string(&back).unwrap(), "kept");
        // Nothing is left behind on either side.
        assert_eq!(fs::read_dir(there.path()).unwrap().count(), 1);
        assert_eq!(fs::read_dir(here.path()).unwrap().count(), 2);
        drop(transfer);
        assert!(Transfer::start(&session).is_ok());
    }
}

mod screen {
    use russh::{
        keys::{signature::Verifier, ssh_key::Signature, Algorithm},
        ChannelStream,
    };
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    use super::*;
    use crate::{
        packets::{tests::packet, Input, Quality, DELTA, HELLO, KEY, PICTURE, PULSE},
        screen::Cast,
    };

    const KEY_IMAGE: [u8; 6] = [0, 0, 0, 1, 0x67, 1];
    const NEXT_IMAGE: [u8; 6] = [0, 0, 0, 1, 0x41, 2];

    #[derive(Clone, Default)]
    pub struct Companion {
        /// The lines received after the proof.
        said: Arc<Mutex<Vec<String>>>,
        /// Refuses with this code instead of showing the screen.
        problem: Option<&'static str>,
    }

    impl Companion {
        pub async fn answer(self, stream: ChannelStream<Msg>, request: String) {
            // The answer to the request goes first.
            tokio::time::sleep(Duration::from_millis(20)).await;
            let (from, mut to) = tokio::io::split(stream);
            let mut from = BufReader::new(from);
            to.write_all(&packet(HELLO, &[9; 32])).await.unwrap();
            let mut proof = [0; 96];
            from.read_exact(&mut proof).await.unwrap();
            let mut message = format!("Dendro Remote screen 1\n{request}\n").into_bytes();
            message.extend_from_slice(&[9; 32]);
            let signature = Signature::new(Algorithm::Ed25519, proof[32..].to_vec()).unwrap();
            let key = seed(7);
            let key = key.public_key().key_data();
            assert_eq!(proof[..32], key.ed25519().unwrap().0);
            key.verify(&message, &signature).unwrap();
            if let Some(code) = self.problem {
                let _ = to.write_all(&packet(b'E', code.as_bytes())).await;
                return;
            }
            let picture = br#"{"width":640,"height":400,"display":3,"displays":[
                {"id":3,"width":2560,"height":1600}]}"#;
            let start = [
                packet(PICTURE, picture),
                packet(KEY, &KEY_IMAGE),
                packet(PULSE, &[]),
                packet(DELTA, &NEXT_IMAGE),
            ];
            to.write_all(&start.concat()).await.unwrap();
            let mut lines = from.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                locked(&self.said).push(line);
            }
        }
    }

    async fn start(session: &Session, ticket: u32, control: bool) -> Result<()> {
        Cast::start(session, &seed(7), ticket, Quality::Sharp, control, 0)
            .await
            .map(drop)
    }

    #[tokio::test]
    async fn the_images_come_one_by_one() {
        let companion = Companion::default();
        let said = companion.said.clone();
        let mac = Mac {
            companion: Some(companion),
            ..Mac::default()
        };
        let session = mac.session().await;
        start(&session, 1, true).await.unwrap();
        let cast = Cast::of(&session, 1).unwrap();
        assert_eq!(cast.next().await.unwrap()[1..], KEY_IMAGE);
        assert!(locked(&said).is_empty());
        assert_eq!(cast.next().await.unwrap()[1..], NEXT_IMAGE);
        cast.input(&[Input::Release {}]).await.unwrap();
        // Another page took over.
        start(&session, 2, false).await.unwrap();
        assert_eq!(cast.next().await, Err("screen-closed"));
        assert!(Cast::of(&session, 1).is_err());
        let cast = Cast::of(&session, 2).unwrap();
        assert_eq!(cast.input(&[Input::Release {}]).await, Err("screen"));
        tokio::time::sleep(Duration::from_millis(50)).await;
        let lines = locked(&said).clone();
        assert_eq!(lines, ["ack", "ping", r#"{"k":"release"}"#, "stop"]);
    }

    #[tokio::test]
    async fn a_refusal_is_explained() {
        let session = Mac::default().session().await;
        assert_eq!(start(&session, 1, false).await, Err("screen-missing"));
        let mac = Mac {
            companion: Some(Companion {
                problem: Some("recording"),
                ..Companion::default()
            }),
            ..Mac::default()
        };
        let session = mac.session().await;
        assert_eq!(start(&session, 1, false).await, Err("screen-recording"));
        assert!(Cast::of(&session, 1).is_err());
    }
}
