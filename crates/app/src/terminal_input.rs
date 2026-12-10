//! Keyboard input and terminal replies share one byte stream. Keep the same
//! decoder across reads, image queries and frame redraws.
mod graphics_probe;
mod graphics_replies;
mod keyboard;
pub(crate) mod pixel_mouse;

use crate::shell_theme::TerminalPaper;
use crossterm::event::{Event, MouseEvent, MouseEventKind};
use graphics_replies::GraphicsReplies;
use keyboard::Keyboard;
use nix::{
    errno::Errno,
    poll::{PollFd, PollFlags, PollTimeout, poll},
    unistd,
};
use ratatui::style::Color;
use ratatui_image::picker::Picker;
use std::{
    cell::{Cell, RefCell},
    fs::File,
    io::{self, IsTerminal, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    task::Poll,
    thread::LocalKey,
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_secs(1);
const ESCAPE_WAIT: Duration = Duration::from_millis(25);

thread_local! { static INPUT: RefCell<Option<Input>> = const { RefCell::new(None) }; }
struct Input {
    tty: File,
    resize_signal: UnixStream,
    registration: signal_hook::SigId,
    replies: GraphicsReplies,
    keyboard: Keyboard,
    cell_events: usize,
    last_wheel: Option<(MouseEvent, bool)>,
    graphics_requested: bool,
    query: Option<graphics_probe::Query>,
    graphics_result: Option<Option<Picker>>,
    escape_deadline: Option<Instant>,
    next_color_query: Option<Instant>,
    unanswered: u8,
}
fn with_input<T>(f: impl FnOnce(&mut Input) -> io::Result<T>) -> io::Result<T> {
    INPUT.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Input::new()?);
        }
        f(slot.as_mut().unwrap())
    })
}

pub(crate) fn listen_for_resize() -> io::Result<()> {
    with_input(|_| Ok(()))
}

pub(crate) fn graphics(wait: bool) -> Poll<Option<Picker>> {
    with_input(|input| {
        if input.graphics_result.is_none() && input.query.is_none() {
            input.query = graphics_probe::Query::start();
            if input.query.is_none() {
                return Ok(Poll::Ready(None));
            }
            input.graphics_requested = true;
        }
        loop {
            if let Some(result) = input.graphics_result.take() {
                return Ok(Poll::Ready(result));
            }
            if !wait {
                return Ok(Poll::Pending);
            }
            input.wait_for_input(None)?;
        }
    })
    .unwrap_or(Poll::Ready(None))
}

pub(crate) fn read(
    paper: &'static LocalKey<Cell<TerminalPaper>>,
    timeout: Option<Duration>,
    watch: bool,
) -> io::Result<Option<Event>> {
    let deadline = timeout.map(|t| Instant::now() + t);
    with_input(|input| input.read(paper, deadline, watch))
}

// A mode switch must not reinterpret mouse events already decoded under the
// previous mode (for example a queued click after Q returns to the library).
fn settle_mouse_coordinates() {
    let _ = with_input(|input| {
        for event in input.keyboard.queued.iter_mut().skip(input.cell_events) {
            pixel_mouse::normalize(event);
        }
        input.cell_events = input.keyboard.queued.len();
        Ok(())
    });
}

/// Apply already-decoded motion before painting the selection. Leave release,
/// resize, and other input in order for the reader's normal dispatch.
pub(crate) fn drain_selection_drags(mut apply: impl FnMut(Event)) -> io::Result<()> {
    with_input(|input| {
        use crossterm::event::{MouseButton, MouseEventKind};
        while matches!(input.keyboard.queued.front(), Some(Event::Mouse(m))
            if m.kind == MouseEventKind::Drag(MouseButton::Left))
        {
            apply(input.pop_event().unwrap());
        }
        Ok(())
    })
}

/// Count consecutive wheel ticks at the same raw pointer position. Never
/// cross a change of direction, input target, or coordinate system.
pub(crate) fn wheel_steps(limit: i32) -> io::Result<i32> {
    with_input(|input| {
        let mut steps = 1;
        if let Some((wheel, cells)) = input.last_wheel {
            while steps < limit
                && (input.cell_events > 0) == cells
                && input.keyboard.queued.front() == Some(&Event::Mouse(wheel))
            {
                input.keyboard.queued.pop_front();
                input.cell_events = input.cell_events.saturating_sub(1);
                steps += 1;
            }
        }
        Ok(steps)
    })
}

impl Input {
    fn new() -> io::Result<Self> {
        let tty = if io::stdin().is_terminal() {
            File::from(io::stdin().as_fd().try_clone_to_owned()?)
        } else {
            File::open("/dev/tty")?
        };
        let (resize_signal, writer) = UnixStream::pair()?;
        let registration =
            signal_hook::low_level::pipe::register(signal_hook::consts::SIGWINCH, writer)?;
        Ok(Self {
            tty,
            resize_signal,
            registration,
            replies: Default::default(),
            keyboard: Default::default(),
            cell_events: 0,
            last_wheel: None,
            graphics_requested: false,
            query: None,
            graphics_result: None,
            escape_deadline: None,
            next_color_query: None,
            unanswered: 0,
        })
    }

    fn pop_event(&mut self) -> Option<Event> {
        let mut event = self.keyboard.queued.pop_front()?;
        self.last_wheel = match event {
            Event::Mouse(m)
                if matches!(
                    m.kind,
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                ) =>
            {
                Some((m, self.cell_events > 0))
            }
            _ => None,
        };
        if self.cell_events > 0 {
            self.cell_events -= 1;
            pixel_mouse::clear_last();
        } else {
            pixel_mouse::normalize(&mut event);
        }
        Some(event)
    }

    fn read(
        &mut self,
        paper: &'static LocalKey<Cell<TerminalPaper>>,
        deadline: Option<Instant>,
        watch: bool,
    ) -> io::Result<Option<Event>> {
        // A short caller timeout can expire before a split Escape sequence is
        // complete. Keep its deadline across calls to read().
        loop {
            if let Some(color) = self.replies.take_background()
                && self.unanswered > 0
            {
                self.unanswered = 0;
                let mut p = paper.get();
                if p.bg != Some(color) {
                    p.bg = Some(color);
                    paper.set(p);
                    self.queue_resize()?;
                }
            }
            if let Some(event) = self.pop_event() {
                return Ok(Some(event));
            }
            let now = Instant::now();
            if !watch || paper.get().bg.is_none() {
                self.next_color_query = None;
            } else if self.next_color_query.is_none_or(|at| at <= now) {
                let mut out = io::stdout().lock();
                out.write_all(b"\x1b]11;?\x07")?;
                out.flush()?;
                self.unanswered = self.unanswered.saturating_add(1);
                self.next_color_query = Some(
                    now + if self.unanswered > 3 {
                        Duration::from_secs(20)
                    } else {
                        PERIOD
                    },
                );
            }
            let escape = self.replies.escape_pending() || self.keyboard.escape_pending();
            if escape {
                self.escape_deadline.get_or_insert(now + ESCAPE_WAIT);
            } else {
                self.escape_deadline = None;
            }
            let wake = deadline
                .into_iter()
                .chain(self.next_color_query)
                .chain(self.escape_deadline)
                .min();
            let timeout = wake.map(|until| {
                PollTimeout::try_from(
                    until
                        .saturating_duration_since(now)
                        .as_millis()
                        .saturating_add(1),
                )
                .unwrap_or(PollTimeout::MAX)
            });
            if self.wait_for_input(timeout)? {
                continue;
            }
            let now = Instant::now();
            if self.escape_deadline.is_some_and(|at| now >= at) {
                let mut bytes = Vec::new();
                self.replies.finish(&mut bytes);
                self.keyboard.feed(&bytes);
                self.keyboard.flush_escape();
                self.escape_deadline = None;
                continue;
            }
            if deadline.is_some_and(|d| now >= d) {
                return Ok(None);
            }
        }
    }

    fn wait_for_input(&mut self, timeout: Option<PollTimeout>) -> io::Result<bool> {
        let mut fds = [
            PollFd::new(self.tty.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.resize_signal.as_fd(), PollFlags::POLLIN),
            PollFd::new(
                self.query.as_ref().map_or(self.tty.as_fd(), |q| q.fd()),
                if self.query.is_some() {
                    PollFlags::POLLIN
                } else {
                    PollFlags::empty()
                },
            ),
        ];
        match poll(&mut fds, timeout) {
            Err(Errno::EINTR) => return Ok(true),
            Err(e) => return Err(e.into()),
            Ok(0) => return Ok(false),
            Ok(_) => {}
        }
        let ready = fds.map(|fd| fd.revents().unwrap_or(PollFlags::POLLERR));
        if !ready[2].is_empty()
            && let Some(query) = &self.query
            && (!ready[2].contains(PollFlags::POLLIN) || query.forward_query().is_err())
        {
            self.graphics_result = self.query.take().map(|query| query.finish());
        }
        let mut buf = [0; 4096];
        if !ready[1].is_empty() {
            unistd::read(&self.resize_signal, &mut buf)?;
            self.queue_resize()?;
        }
        if !ready[0].is_empty() {
            let size = unistd::read(&self.tty, &mut buf)?;
            if size == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            if self.escape_deadline.take().is_some()
                && self.replies.lone_escape()
                && !matches!(buf[0], b'[' | b']' | b'_' | b'O')
            {
                // Esc followed by a separate write (e.g. Space, m) is a key
                // of its own. A split CSI/OSC prefix can still continue here.
                let mut escape = Vec::new();
                self.replies.finish(&mut escape);
                self.keyboard.feed(&escape);
                self.keyboard.flush_escape();
            }
            let mut bytes = Vec::with_capacity(size);
            // A slow emulator can deliver graphics replies after the picker timed out.
            let mut replies = Vec::new();
            let mut complete = false;
            for &byte in &buf[..size] {
                complete |=
                    self.replies
                        .push(byte, self.graphics_requested, &mut bytes, &mut replies);
            }
            self.keyboard.feed(&bytes);
            if let Some(query) = &mut self.query {
                query.reply(&replies, complete);
            }
        }
        Ok(true)
    }

    fn queue_resize(&mut self) -> io::Result<()> {
        let (w, h) = crossterm::terminal::size()?;
        self.keyboard.queued.push_back(Event::Resize(w, h));
        Ok(())
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        signal_hook::low_level::unregister(self.registration);
    }
}

fn parse(s: &str) -> Option<Color> {
    let mut channels = s.strip_prefix("11;rgb:")?.split('/');
    let mut next = || {
        let s = channels.next()?;
        if !(1..=4).contains(&s.len()) {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        let top = (1u32 << (s.len() * 4)) - 1;
        Some(((v * 255 + top / 2) / top) as u8)
    };
    let color = Color::Rgb(next()?, next()?, next()?);
    channels.next().is_none().then_some(color)
}
