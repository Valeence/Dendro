//! The terminal. The Mac draws on a grid kept here, and the page only receives the lines that
//! changed, as text: nothing the Mac sends is ever read as a page.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use russh::{client, ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use serde::Serialize;
use tokio::{sync::Notify, time::timeout};
use tokio_util::sync::CancellationToken;
use vt100::{Callbacks, Color, Parser, Screen};

use crate::{
    session::{self, locked, Session},
    Result,
};

const SCROLLBACK: usize = 4000;

/// Side by side cells that look the same.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Run {
    text: String,
    /// How many cells it covers, which is not its number of letters.
    cells: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    ink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paper: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dim: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    underline: bool,
}

impl Run {
    fn looks_like(&self, other: &Self) -> bool {
        self.ink == other.ink
            && self.paper == other.paper
            && self.bold == other.bold
            && self.dim == other.dim
            && self.italic == other.italic
            && self.underline == other.underline
    }
}

type Line = Vec<Run>;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Frame {
    pub version: u64,
    /// The lines that changed, with their place.
    pub lines: Vec<(usize, Line)>,
    rows: u16,
    cursor: Option<(u16, u16)>,
    /// How many lines above the last ones are shown.
    back: usize,
    /// The arrows and the paste are not sent the same way to every program.
    app_cursor: bool,
    bracketed_paste: bool,
    alternate: bool,
}

/// Answers the programs that ask what this terminal is and where the cursor is.
#[derive(Default)]
struct Answers(Vec<u8>);

impl Callbacks for Answers {
    fn unhandled_csi(
        &mut self,
        screen: &mut Screen,
        first: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        letter: char,
    ) {
        let param = params.first().and_then(|param| param.first());
        let answer = match (first, letter, param) {
            (None, 'c', None | Some(0)) => "\x1b[?1;2c".into(),
            (None, 'n', Some(5)) => "\x1b[0n".into(),
            (None, 'n', Some(6)) => {
                let (row, column) = screen.cursor_position();
                format!("\x1b[{};{}R", row + 1, column + 1)
            }
            _ => return,
        };
        if self.0.len() < 1024 {
            self.0.extend_from_slice(answer.as_bytes());
        }
    }
}

struct Grid {
    parser: Parser<Answers>,
    version: u64,
    /// What the page has.
    shown: Vec<Line>,
    /// Counts the reads. A page that comes back asks again while its last question still waits, and
    /// only one of them may take the lines that changed.
    turn: u64,
}

impl Grid {
    fn new(columns: u16, rows: u16) -> Self {
        Self {
            parser: Parser::new_with_callbacks(rows, columns, SCROLLBACK, Answers::default()),
            version: 1,
            shown: Vec::new(),
            turn: 0,
        }
    }

    /// The library gives up on a few absurd states, such as half of a wide letter at the edge. The
    /// terminal then starts again from an empty grid.
    fn change(&mut self, act: impl FnOnce(&mut Parser<Answers>)) {
        let (rows, columns) = self.parser.screen().size();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            act(&mut self.parser);
        }));
        if result.is_err() {
            self.parser = Self::new(columns, rows).parser;
        }
        self.version += 1;
    }

    /// Returns what the Mac is waiting for.
    fn receive(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.change(|parser| parser.process(bytes));
        std::mem::take(&mut self.parser.callbacks_mut().0)
    }

    fn resize(&mut self, columns: u16, rows: u16) {
        self.change(|parser| parser.screen_mut().set_size(rows, columns));
    }

    fn frame(&mut self, all: bool) -> Frame {
        let screen = self.parser.screen();
        let (rows, columns) = screen.size();
        if all || self.shown.len() != rows as usize {
            self.shown = vec![Vec::new(); rows as usize];
        }
        let mut lines = Vec::new();
        for row in 0..rows {
            let line = line_of(screen, row, columns);
            let shown = &mut self.shown[row as usize];
            if all || *shown != line {
                shown.clone_from(&line);
                lines.push((row as usize, line));
            }
        }
        let back = screen.scrollback();
        Frame {
            version: self.version,
            lines,
            rows,
            cursor: (!screen.hide_cursor() && back == 0).then(|| screen.cursor_position()),
            back,
            app_cursor: screen.application_cursor(),
            bracketed_paste: screen.bracketed_paste(),
            alternate: screen.alternate_screen(),
        }
    }
}

fn line_of(screen: &Screen, row: u16, columns: u16) -> Line {
    let mut line: Line = Vec::new();
    for column in 0..columns {
        let Some(cell) = screen.cell(row, column) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let (mut ink, mut paper) = (color(cell.fgcolor()), color(cell.bgcolor()));
        if cell.inverse() {
            // The page knows what the usual colours are.
            (ink, paper) = (paper.or(Some("paper".into())), ink.or(Some("ink".into())));
        }
        let run = Run {
            text: if cell.has_contents() {
                cell.contents().into()
            } else {
                " ".into()
            },
            cells: if cell.is_wide() { 2 } else { 1 },
            ink,
            paper,
            bold: cell.bold(),
            dim: cell.dim(),
            italic: cell.italic(),
            underline: cell.underline(),
        };
        // A wide letter stands alone, so that the page can give it the width of two cells.
        match line.last_mut() {
            Some(last)
                if run.cells == 1
                    && last.cells as usize == last.text.chars().count()
                    && run.text.chars().count() == 1
                    && last.looks_like(&run) =>
            {
                last.text.push_str(&run.text);
                last.cells += 1;
            }
            _ => line.push(run),
        }
    }
    // Most lines end with nothing.
    if let Some(last) = line.last_mut() {
        if last.paper.is_none() && !last.underline {
            let kept = last.text.trim_end_matches(' ').len();
            last.cells -= (last.text.len() - kept) as u16;
            last.text.truncate(kept);
            if last.text.is_empty() {
                line.pop();
            }
        }
    }
    line
}

/// The number of one of the usual colours, or `#rrggbb`.
fn color(color: Color) -> Option<String> {
    match color {
        Color::Default => None,
        Color::Idx(index) if index < 16 => Some(index.to_string()),
        Color::Idx(index) => {
            let (r, g, b) = if index >= 232 {
                let grey = 8 + 10 * (index - 232);
                (grey, grey, grey)
            } else {
                let index = index - 16;
                let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
                (level(index / 36), level(index / 6 % 6), level(index % 6))
            };
            Some(format!("#{r:02x}{g:02x}{b:02x}"))
        }
        Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
    }
}

pub fn size(columns: u16, rows: u16) -> (u16, u16) {
    (columns.clamp(10, 400), rows.clamp(4, 160))
}

pub struct Shell {
    grid: Mutex<Grid>,
    changed: Notify,
    writer: ChannelWriteHalf<client::Msg>,
    stop: CancellationToken,
}

impl Shell {
    pub async fn open(session: &Session, columns: u16, rows: u16) -> Result<Arc<Self>> {
        let (columns, rows) = size(columns, rows);
        let mut channel = session
            .ssh
            .channel_open_session()
            .await
            .map_err(|_| "terminal")?;
        channel
            .request_pty(
                true,
                "xterm-256color",
                columns.into(),
                rows.into(),
                0,
                0,
                &[],
            )
            .await
            .map_err(|_| "terminal")?;
        session::accepted(&mut channel)
            .await
            .map_err(|_| "terminal")?;
        channel.request_shell(true).await.map_err(|_| "terminal")?;
        session::accepted(&mut channel)
            .await
            .map_err(|_| "terminal")?;
        let (reader, writer) = channel.split();
        let shell = Arc::new(Self {
            grid: Mutex::new(Grid::new(columns, rows)),
            changed: Notify::new(),
            writer,
            stop: session.stop.child_token(),
        });
        tokio::spawn(shell.clone().listen(reader));
        if let Some(old) = locked(&session.shell).replace(shell.clone()) {
            old.close();
        }
        Ok(shell)
    }

    async fn listen(self: Arc<Self>, mut reader: ChannelReadHalf) {
        // Also when reading what the Mac sent fails.
        let _over = Over(self.clone());
        loop {
            let message = tokio::select! {
                _ = self.stop.cancelled() => break,
                message = reader.wait() => message,
            };
            match message {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    let answer = locked(&self.grid).receive(&data);
                    self.changed.notify_waiters();
                    if !answer.is_empty() && self.writer.data_bytes(answer).await.is_err() {
                        break;
                    }
                }
                None | Some(ChannelMsg::Close | ChannelMsg::Eof | ChannelMsg::Failure) => break,
                _ => {}
            }
        }
        let _ = timeout(Duration::from_secs(2), self.writer.close()).await;
    }

    /// Waits for something new since `seen`, 0 for everything. `None` once the terminal is closed,
    /// or when another read has taken the place of this one.
    pub async fn read(&self, seen: u64) -> Option<Frame> {
        let turn = {
            let mut grid = locked(&self.grid);
            grid.turn += 1;
            grid.turn
        };
        self.changed.notify_waiters();
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            // Before looking, or a change in between would be missed.
            changed.as_mut().enable();
            {
                let mut grid = locked(&self.grid);
                if grid.turn != turn {
                    return None;
                }
                if grid.version > seen {
                    return Some(grid.frame(seen == 0));
                }
            }
            if self.stop.is_cancelled() {
                return None;
            }
            changed.await;
        }
    }

    pub async fn write(&self, text: String) -> Result<()> {
        if text.len() > 256 * 1024 {
            return Err("paste");
        }
        self.scroll_to(0);
        for part in text.into_bytes().chunks(32 * 1024) {
            timeout(
                Duration::from_secs(12),
                self.writer.data_bytes(part.to_vec()),
            )
            .await
            .map_err(|_| "slow")?
            .map_err(|_| "terminal")?;
        }
        Ok(())
    }

    /// Up when positive.
    pub fn scroll(&self, lines: i32) {
        let back = locked(&self.grid).parser.screen().scrollback();
        self.scroll_to(back.saturating_add_signed(lines as isize));
    }

    fn scroll_to(&self, back: usize) {
        let mut grid = locked(&self.grid);
        let screen = grid.parser.screen_mut();
        let before = screen.scrollback();
        screen.set_scrollback(back);
        if screen.scrollback() != before {
            grid.version += 1;
            self.changed.notify_waiters();
        }
    }

    pub async fn resize(&self, columns: u16, rows: u16) -> Result<()> {
        let (columns, rows) = size(columns, rows);
        {
            let mut grid = locked(&self.grid);
            if grid.parser.screen().size() == (rows, columns) {
                return Ok(());
            }
            grid.resize(columns, rows);
        }
        self.changed.notify_waiters();
        self.writer
            .window_change(columns.into(), rows.into(), 0, 0)
            .await
            .map_err(|_| "terminal")
    }

    pub fn is_open(&self) -> bool {
        !self.stop.is_cancelled()
    }

    pub fn close(&self) {
        self.stop.cancel();
        self.changed.notify_waiters();
    }
}

struct Over(Arc<Shell>);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(frame: &Frame) -> Vec<String> {
        let mut all = vec![String::new(); frame.rows as usize];
        for (row, line) in &frame.lines {
            all[*row] = line.iter().map(|run| run.text.as_str()).collect();
        }
        all
    }

    #[test]
    fn only_the_lines_that_changed_are_sent() {
        let mut grid = Grid::new(20, 4);
        grid.receive(b"hello\r\nworld");
        let frame = grid.frame(true);
        assert_eq!(text(&frame), ["hello", "world", "", ""]);
        assert_eq!(frame.cursor, Some((1, 5)));
        grid.receive(b"!");
        let frame = grid.frame(false);
        assert_eq!(frame.lines.len(), 1);
        assert_eq!(frame.lines[0].0, 1);
        assert!(grid.frame(false).lines.is_empty());
    }

    #[test]
    fn colours_make_runs() {
        let mut grid = Grid::new(30, 4);
        grid.receive("a\x1b[1;31mred\x1b[0m\x1b[7m x \x1b[0m日本 é".as_bytes());
        let line = &grid.frame(true).lines[0].1;
        let texts: Vec<_> = line.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["a", "red", " x ", "日", "本", " é"]);
        assert!(line[1].bold && line[1].ink.as_deref() == Some("1"));
        assert_eq!(line[2].paper.as_deref(), Some("ink"));
        assert_eq!(line[2].ink.as_deref(), Some("paper"));
        assert_eq!((line[3].cells, line[5].cells), (2, 2));
        assert_eq!(color(Color::Idx(16)).unwrap(), "#000000");
        assert_eq!(color(Color::Idx(231)).unwrap(), "#ffffff");
        assert_eq!(color(Color::Idx(255)).unwrap(), "#eeeeee");
    }

    #[test]
    fn programs_get_their_answers() {
        let mut grid = Grid::new(20, 4);
        assert_eq!(grid.receive(b"ab\x1b[6n"), b"\x1b[1;3R");
        assert_eq!(grid.receive(b"\x1b[c"), b"\x1b[?1;2c");
        assert_eq!(grid.receive(b"\x1b[5n"), b"\x1b[0n");
        assert!(grid.receive(b"\x1b[>4;2m").is_empty());
        // The Mac cannot make this PC answer without end.
        assert!(grid.receive(&b"\x1b[c".repeat(9000)).len() < 1100);
    }

    #[test]
    fn the_lines_that_went_up_can_be_read_again() {
        let mut grid = Grid::new(20, 4);
        for number in 0..20 {
            grid.receive(format!("line {number}\r\n").as_bytes());
        }
        assert_eq!(text(&grid.frame(true))[0], "line 17");
        grid.parser.screen_mut().set_scrollback(5);
        let frame = grid.frame(false);
        assert_eq!((frame.back, frame.cursor), (5, None));
        assert_eq!(text(&frame)[0], "line 12");
    }

    /// Whatever the Mac sends, the grid survives.
    #[test]
    fn nonsense_does_no_harm() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        const PARTS: [&str; 16] = [
            "\x1b[",
            "\x1b]",
            "\x1b",
            ";",
            "?",
            "9999",
            "0",
            "H",
            "J",
            "K",
            "m",
            "r",
            "é",
            "日",
            "\r\n",
            "\x1b[?1049h",
        ];
        let mut grid = Grid::new(20, 6);
        for turn in 0..4000 {
            let mut bytes = Vec::new();
            for _ in 0..next() % 40 {
                let pick = next();
                if pick % 3 == 0 {
                    bytes.push((pick >> 8) as u8);
                } else {
                    bytes.extend_from_slice(PARTS[(pick >> 8) as usize % PARTS.len()].as_bytes());
                }
            }
            grid.receive(&bytes);
            if turn % 7 == 0 {
                let (columns, rows) = size(next() as u16 % 60, next() as u16 % 30);
                grid.resize(columns, rows);
            }
            if turn % 11 == 0 {
                grid.parser
                    .screen_mut()
                    .set_scrollback(next() as usize % 50);
            }
            grid.frame(turn % 5 == 0);
        }
    }
}
