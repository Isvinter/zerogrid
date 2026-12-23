//! What the thread `calls` knows and what it does next: the machine, whether
//! there is to be a connection to the server, and the jobs that came of it.
//! Knows no network; time comes in as `Instant`.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use core_sync::call::{PING_EVERY, ToDevice, ToServer, TurnAccess};
use core_sync::call_socket::CallCutter;
use core_sync::error::SyncError;
use uuid::Uuid;

use super::CallObserver;
use super::machine::{CallTiming, CallView, Event, Machine, MediaEvent, MediaOrder, Order};

/// The pauses between two tries to connect, the last one again and again.
const PAUSES: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(60),
];
/// The pause while a call or a wake-up waits for the connection.
const PAUSE_IN_CALL: Duration = Duration::from_secs(1);
/// A try that runs longer than this is given up for a new one when the app
/// comes back: it may have slept in between.
const PATIENCE: Duration = Duration::from_secs(3);

/// What the thread does, one after the other. `W` is the writing half of a
/// connection, `line` the number of the connection.
pub(super) enum Job<W> {
    /// Starts a thread that connects and reads.
    Connect(u64),
    /// Writes to this connection from now on.
    Take(u64, W),
    /// Dropped if the connection is no longer the one written to.
    Send(u64, ToServer),
    Close(u64),
    /// Starts a thread that fetches the access to the relay for this call.
    FetchAccess(Uuid),
    Tell(News),
    /// Says that everything before is done.
    Reached(Sender<()>),
}

/// What the observer is told.
pub(super) enum News {
    Call(CallView),
    Media(Uuid, MediaOrder),
    NothingRings,
}

pub(super) enum Next<W> {
    Do(Job<W>),
    /// Until this time, or until something changes.
    Wait(Option<Instant>),
    /// The app is closed.
    Over,
}

/// Why there is no connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    /// There is no access to the server that is set, or that connects no
    /// calls, or not for this device. Trying again soon is of no use.
    Refused,
    /// It could not be reached, or the connection broke.
    Broken,
}

/// The connection to the server. Each try has a number of its own; whatever
/// comes with another number than this one is left over and dropped.
enum Line {
    Down {
        since: Instant,
    },
    Trying {
        number: u64,
        since: Instant,
    },
    Up {
        number: u64,
        pinged: Instant,
        /// The last message, or when it began to matter that one comes.
        heard: Instant,
        /// The last `Start` or `Accept`.
        asked: Option<Instant>,
    },
}

pub(super) struct State<W> {
    machine: Machine,
    /// The account that is open.
    owner: Option<Uuid>,
    /// The app is in front and wants to hear of calls.
    listens: bool,
    /// So many are signing the device out: no connection meanwhile.
    holds: usize,
    line: Line,
    /// Closes the connection that is up, also in the middle of a write.
    pub(super) cutter: Option<CallCutter>,
    /// The number of the last try.
    last: u64,
    /// Tries that failed in a row.
    failed: usize,
    /// The machine needed the connection when last looked at.
    needed: bool,
    /// The last connection was given up early, see [`State::broken_at`], and
    /// the server has answered nothing since.
    impatient: bool,
    jobs: VecDeque<Job<W>>,
    pub(super) observer: Option<Arc<dyn CallObserver>>,
    /// The thread runs.
    pub(super) thread: bool,
    pub(super) closed: bool,
}

impl<W> State<W> {
    pub(super) fn new(now: Instant) -> State<W> {
        State {
            machine: Machine::default(),
            owner: None,
            listens: false,
            holds: 0,
            line: Line::Down { since: now },
            cutter: None,
            last: 0,
            failed: 0,
            needed: false,
            impatient: false,
            jobs: VecDeque::new(),
            observer: None,
            thread: false,
            closed: false,
        }
    }

    pub(super) fn set_timing(&mut self, timing: CallTiming) {
        self.machine.set_timing(timing);
    }

    pub(super) fn view(&self, now: Instant) -> Option<CallView> {
        self.machine.view(now)
    }

    /// Whether the thread has something to do or to wait for.
    pub(super) fn is_busy(&self) -> bool {
        self.wants_line() || !self.jobs.is_empty() || self.machine.next_due().is_some()
    }

    fn wants_line(&self) -> bool {
        let wanted = self.listens || self.machine.needs_socket();
        wanted && self.owner.is_some() && self.holds == 0
    }

    // --- from the app ------------------------------------------------------

    /// Begins a call, unless there is one.
    pub(super) fn start(&mut self, call: Uuid, peer: Uuid, name: String, now: Instant) -> bool {
        if self.machine.current().is_some() {
            return false;
        }
        self.act(Event::Start { call, peer, name }, now);
        self.try_now();
        true
    }

    /// The user answers, declines or hangs up.
    pub(super) fn decide(&mut self, event: Event, now: Instant) {
        self.act(event, now);
        self.try_now();
    }

    /// Something from the app's WebRTC; what belongs to another call than the
    /// one that runs is dropped.
    pub(super) fn media(&mut self, call: Uuid, event: MediaEvent, now: Instant) {
        if self.machine.is_current(call) {
            self.act(Event::Media(event), now);
        }
    }

    pub(super) fn listen(&mut self, on: bool, now: Instant) {
        self.listens = on;
        if on {
            self.hurry(now);
        }
    }

    pub(super) fn woken(&mut self, now: Instant) {
        self.act(Event::Woken, now);
        if self.owner.is_none() {
            self.act(Event::Refused, now);
        }
        self.hurry(now);
    }

    pub(super) fn network_changed(&mut self, now: Instant) {
        self.act(Event::NetworkChanged, now);
        self.try_now();
    }

    // --- from the account ---------------------------------------------------

    /// `owner` is the open account from now on, perhaps with a new access.
    /// The call of another one ends.
    pub(super) fn scope_changed(&mut self, owner: Option<Uuid>, now: Instant) {
        if self.owner != owner {
            self.act(Event::SignedOut, now);
            self.hang_up_line(now);
            self.owner = owner;
        }
        // A try under way may still use the access of before.
        if matches!(self.line, Line::Trying { .. }) {
            self.line = Line::Down { since: now };
        }
        self.try_now();
    }

    /// The access of `user` is gone.
    pub(super) fn access_gone(&mut self, user: Uuid, now: Instant) {
        if self.owner == Some(user) {
            self.act(Event::SignedOut, now);
            self.hang_up_line(now);
            self.failed = PAUSES.len();
        }
    }

    /// The device is about to be signed out: ends the call and connects no
    /// more until [`State::release`]. Returns whether `reached` will tell
    /// when the server was told.
    pub(super) fn hold(&mut self, reached: Sender<()>, now: Instant) -> bool {
        self.act(Event::SignedOut, now);
        self.holds += 1;
        let tells = !self.closed && self.jobs.iter().any(|job| matches!(job, Job::Send(..)));
        if tells {
            self.jobs.push_back(Job::Reached(reached));
        }
        tells
    }

    pub(super) fn release(&mut self) {
        self.holds = self.holds.saturating_sub(1);
    }

    /// The app closes: the other side is told if that is possible right now,
    /// the observer hears nothing any more. It is returned to be dropped once
    /// the lock is free, as it may hold the app.
    pub(super) fn close(&mut self, now: Instant) -> Option<Arc<dyn CallObserver>> {
        self.act(Event::SignedOut, now);
        self.closed = true;
        self.observer.take()
    }

    // --- from the other threads ----------------------------------------------

    /// The try `number` has connected. `false` if it is not wanted any more.
    pub(super) fn connected(&mut self, number: u64, writer: W, now: Instant) -> bool {
        if self.closed || !matches!(self.line, Line::Trying { number: n, .. } if n == number) {
            return false;
        }
        self.line = Line::Up {
            number,
            pinged: now,
            heard: now,
            asked: None,
        };
        self.jobs.push_back(Job::Take(number, writer));
        self.act(Event::SocketUp, now);
        true
    }

    /// A message of the connection `number`; `false` if that is replaced.
    pub(super) fn heard(&mut self, number: u64, message: ToDevice, now: Instant) -> bool {
        match &mut self.line {
            Line::Up {
                number: n, heard, ..
            } if *n == number && !self.closed => *heard = now,
            _ => return false,
        }
        match message {
            // Comes without having been asked for.
            ToDevice::Welcome { .. } => self.failed = 0,
            _ => self.impatient = false,
        }
        self.act(Event::Server(message), now);
        true
    }

    /// The try or the connection `number` is over.
    pub(super) fn failed(&mut self, number: u64, failure: Failure, now: Instant) {
        if self.is_line(number) {
            self.cut();
            self.hang_up_line(now);
            self.failed = match failure {
                Failure::Refused => PAUSES.len(),
                Failure::Broken => self.failed + 1,
            };
            if failure == Failure::Refused {
                self.act(Event::Refused, now);
            }
        }
    }

    /// Whether the try or the connection `number` is the newest.
    pub(super) fn is_line(&self, number: u64) -> bool {
        !self.closed
            && match self.line {
                Line::Down { .. } => false,
                Line::Trying { number: n, .. } | Line::Up { number: n, .. } => n == number,
            }
    }

    /// The answer to [`Job::FetchAccess`].
    pub(super) fn access(
        &mut self,
        call: Uuid,
        access: Result<TurnAccess, SyncError>,
        now: Instant,
    ) {
        // Every call asks for its own.
        if self.machine.is_current(call) {
            self.act(Event::Access(access), now);
        }
    }

    // --- the thread ------------------------------------------------------------

    pub(super) fn next(&mut self, now: Instant) -> Next<W> {
        if self.closed {
            let told = |job: &Job<W>| matches!(job, Job::Take(..) | Job::Send(..) | Job::Close(_));
            self.jobs.retain(told);
            return self.jobs.pop_front().map_or(Next::Over, Next::Do);
        }
        if self.machine.next_due().is_some_and(|due| due <= now) {
            let before = self.machine.current();
            let orders = self.machine.tick(now);
            self.carry_out(before, orders, now);
        }
        if let Some(job) = self.jobs.pop_front() {
            return Next::Do(job);
        }
        let broken_at = self.broken_at();
        if broken_at.is_some_and(|at| at <= now) {
            self.cut();
            self.hang_up_line(now);
            self.try_now();
            self.impatient = true;
            return self.next(now);
        }
        let wanted = self.wants_line();
        let due = match self.line {
            Line::Up { .. } if !wanted => {
                self.hang_up_line(now);
                return self.next(now);
            }
            Line::Up {
                number,
                ref mut pinged,
                ..
            } => {
                let every = match self.machine.needs_socket() {
                    true => self.machine.timing().ping,
                    false => PING_EVERY,
                };
                let due = *pinged + every;
                if due <= now {
                    *pinged = now;
                    return Next::Do(Job::Send(number, ToServer::Ping));
                }
                Some(due)
            }
            Line::Trying { .. } if !wanted => {
                self.line = Line::Down { since: now };
                None
            }
            Line::Down { since } if wanted => {
                let due = since + self.pause();
                if due <= now {
                    self.last += 1;
                    let number = self.last;
                    self.line = Line::Trying { number, since: now };
                    return Next::Do(Job::Connect(number));
                }
                Some(due)
            }
            Line::Trying { .. } | Line::Down { .. } => None,
        };
        let dues = [due, broken_at, self.machine.next_due()];
        Next::Wait(dues.into_iter().flatten().min())
    }

    /// When the connection counts as broken if the server stays silent: a
    /// line that dies without a sign would be noticed far too late for a call
    /// by the reading half. Only one connection is given up like this until
    /// the server has answered something, or the app or the user wants a new
    /// try. So a server that is slow, but works, is not left again and again.
    fn broken_at(&self) -> Option<Instant> {
        let Line::Up { heard, asked, .. } = self.line else {
            return None;
        };
        if self.impatient || !self.machine.needs_socket() {
            return None;
        }
        let timing = self.machine.timing();
        let asked = asked.filter(|_| self.machine.awaits_answer());
        let answer = asked.map(|at| at + timing.answer);
        answer.into_iter().chain([heard + timing.silence]).min()
    }

    /// The pause since the connection broke or could not be made.
    fn pause(&self) -> Duration {
        match self.failed {
            0 => Duration::ZERO,
            _ if self.machine.needs_socket() => PAUSE_IN_CALL,
            n => PAUSES[n.min(PAUSES.len()) - 1],
        }
    }

    /// The next try is made at once.
    pub(super) fn try_now(&mut self) {
        self.failed = 0;
        self.impatient = false;
    }

    /// As [`State::try_now`], also in place of a try that takes long.
    fn hurry(&mut self, now: Instant) {
        self.try_now();
        if matches!(self.line, Line::Trying { since, .. } if since + PATIENCE <= now) {
            self.line = Line::Down { since: now };
        }
    }

    /// Lets the machine take in `event`.
    fn act(&mut self, event: Event, now: Instant) {
        if self.closed {
            return;
        }
        let before = self.machine.current();
        let orders = self.machine.handle(event, now);
        self.carry_out(before, orders, now);
    }

    /// Makes jobs of `orders`. They are about one call at most: the one there
    /// is now, or if that has just ended, the one `before`.
    fn carry_out(&mut self, before: Option<Uuid>, orders: Vec<Order>, now: Instant) {
        let call = self.machine.current().or(before);
        let needs = self.machine.needs_socket();
        if needs
            && !self.needed
            && let Line::Up { heard, .. } = &mut self.line
        {
            // Until now there were fewer pings, and fewer answers.
            *heard = now;
        }
        self.needed = needs;
        for order in orders {
            let job = match order {
                Order::Send(message) => match &mut self.line {
                    Line::Up { number, asked, .. } => {
                        if matches!(message, ToServer::Start { .. } | ToServer::Accept { .. }) {
                            *asked = Some(now);
                        }
                        Some(Job::Send(*number, message))
                    }
                    Line::Down { .. } | Line::Trying { .. } => None,
                },
                Order::FetchAccess => call.map(Job::FetchAccess),
                Order::Media(order) => call.map(|call| Job::Tell(News::Media(call, order))),
                Order::Show(view) => Some(Job::Tell(News::Call(view))),
                Order::NothingRings => Some(Job::Tell(News::NothingRings)),
                Order::Reconnect => {
                    self.cut();
                    self.close_line(now);
                    self.try_now();
                    None
                }
            };
            self.jobs.extend(job);
        }
    }

    /// Gives up the connection or the try, and tells the machine.
    fn hang_up_line(&mut self, now: Instant) {
        self.close_line(now);
        self.act(Event::SocketDown, now);
    }

    /// The connection is of no use any more: what is still to be written
    /// fails at once instead of holding up the observer. The machine says
    /// again on the next one what matters, except that a call ended by
    /// signing out: the next one may be that of another account. The server
    /// learns of that by the end of the access or by the silence.
    fn cut(&mut self) {
        if let Some(cutter) = self.cutter.take() {
            cutter.cut();
        }
    }

    /// Gives up the connection after what is still to be written to it.
    fn close_line(&mut self, now: Instant) {
        if let Line::Up { number, .. } = self.line {
            self.jobs.push_back(Job::Close(number));
        }
        self.cutter = None;
        self.line = Line::Down { since: now };
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use core_sync::call::{EndReason, Incoming, PING_IN_CALL};

    use super::super::machine::{CallEnd, CallPhase};
    use super::*;

    const CALL: Uuid = Uuid::from_u128(1);
    const OTHER: Uuid = Uuid::from_u128(2);
    const ME: Uuid = Uuid::from_u128(10);
    const PEER: Uuid = Uuid::from_u128(11);

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    /// A job in short.
    fn word(job: &Job<()>) -> String {
        match job {
            Job::Connect(n) => format!("connect {n}"),
            Job::Take(n, ()) => format!("take {n}"),
            Job::Send(n, message) => {
                let name = format!("{message:?}");
                format!("send {n} {}", name.split(' ').next().unwrap())
            }
            Job::Close(n) => format!("close {n}"),
            Job::FetchAccess(_) => "access".into(),
            Job::Tell(News::Call(view)) => format!("{:?}", view.phase),
            Job::Tell(News::Media(_, order)) => {
                let name = format!("{order:?}");
                name.split(' ').next().unwrap().to_owned()
            }
            Job::Tell(News::NothingRings) => "nothing rings".into(),
            Job::Reached(_) => "reached".into(),
        }
    }

    /// All that is to be done by `now`, and when to look again.
    fn jobs(state: &mut State<()>, now: Instant) -> (Vec<String>, Option<Instant>) {
        let mut words = Vec::new();
        loop {
            match state.next(now) {
                Next::Do(job) => words.push(word(&job)),
                Next::Wait(until) => return (words, until),
                Next::Over => {
                    words.push("over".into());
                    return (words, None);
                }
            }
            assert!(words.len() < 50, "{words:?}");
        }
    }

    fn done(state: &mut State<()>, now: Instant) -> Vec<String> {
        jobs(state, now).0
    }

    fn signed_in(now: Instant) -> State<()> {
        let mut state = State::new(now);
        state.scope_changed(Some(ME), now);
        state
    }

    /// In front, with the connection number 1.
    fn connected(now: Instant) -> State<()> {
        let mut state = signed_in(now);
        state.listen(true, now);
        assert_eq!(done(&mut state, now), ["connect 1"]);
        assert!(state.connected(1, (), now));
        assert!(state.heard(1, ToDevice::Welcome { ringing: None }, now));
        assert_eq!(done(&mut state, now), ["take 1"]);
        state
    }

    fn rings(call: Uuid) -> ToDevice {
        ToDevice::Incoming(Incoming {
            call,
            from: PEER,
            name: "Kim".into(),
        })
    }

    fn accepted(call: Uuid) -> ToDevice {
        let replaces = None;
        ToDevice::Accepted { call, replaces }
    }

    /// Accepted, and the app has opened its WebRTC.
    fn in_call(now: Instant) -> State<()> {
        let mut state = connected(now);
        state.heard(1, rings(CALL), now);
        state.decide(Event::Answer(CALL), now);
        state.heard(1, accepted(CALL), now);
        let access = TurnAccess {
            urls: Vec::new(),
            username: String::new(),
            credential: String::new(),
            ttl_s: 7200,
        };
        state.access(CALL, Ok(access), now);
        let words = done(&mut state, now);
        assert_eq!(words.last().unwrap(), "Open", "{words:?}");
        state
    }

    #[test]
    fn a_connection_only_while_wanted() {
        let now = Instant::now();
        let mut state = State::new(now);
        // Nobody is signed in.
        state.listen(true, now);
        assert_eq!(jobs(&mut state, now), (vec![], None));
        state.listen(false, now);
        state.scope_changed(Some(ME), now);
        assert!(!state.is_busy());
        assert_eq!(jobs(&mut state, now), (vec![], None));

        let mut state = connected(now);
        state.listen(false, now);
        assert_eq!(done(&mut state, now), ["close 1"]);
        // A wake-up needs one, until it is clear that nothing rings.
        state.woken(now);
        assert_eq!(done(&mut state, now), ["connect 2"]);
        state.connected(2, (), now);
        state.heard(2, ToDevice::Welcome { ringing: None }, now);
        let words = done(&mut state, now);
        assert_eq!(words, ["take 2", "nothing rings", "close 2"]);
        // One that comes when it is no longer wanted is not taken.
        state.listen(true, now);
        assert_eq!(done(&mut state, now), ["connect 3"]);
        state.listen(false, now);
        assert_eq!(jobs(&mut state, now), (vec![], None));
        assert!(!state.connected(3, (), now));
    }

    #[test]
    fn the_pauses_grow_unless_a_call_waits() {
        let mut now = Instant::now();
        let mut state = signed_in(now);
        state.listen(true, now);
        let mut number = 0;
        for pause in [1, 2, 5, 15, 60, 60] {
            number += 1;
            assert_eq!(done(&mut state, now), [format!("connect {number}")]);
            state.failed(number, Failure::Broken, now);
            assert_eq!(jobs(&mut state, now), (vec![], Some(now + secs(pause))));
            now += secs(pause);
        }
        // Asked for by the app: at once, and from the beginning.
        assert_eq!(done(&mut state, now), ["connect 7"]);
        state.failed(7, Failure::Refused, now);
        assert_eq!(jobs(&mut state, now).1, Some(now + secs(60)));
        state.network_changed(now);
        assert_eq!(done(&mut state, now), ["connect 8"]);
        state.failed(8, Failure::Broken, now);
        assert_eq!(jobs(&mut state, now).1, Some(now + secs(1)));

        // During a call every second.
        assert!(state.start(CALL, PEER, "Kim".into(), now));
        let words = done(&mut state, now);
        assert_eq!(words, ["access", "Calling", "connect 9"]);
        for number in 9..12 {
            state.failed(number, Failure::Broken, now);
            assert_eq!(jobs(&mut state, now).1, Some(now + secs(1)));
            now += secs(1);
            let connects = format!("connect {}", number + 1);
            assert_eq!(done(&mut state, now), [connects]);
        }
    }

    #[test]
    fn a_try_that_slept_is_given_up() {
        let now = Instant::now();
        let mut state = signed_in(now);
        state.listen(true, now);
        assert_eq!(done(&mut state, now), ["connect 1"]);
        state.woken(now + secs(1));
        assert!(done(&mut state, now + secs(1)).is_empty());
        let later = now + secs(4);
        state.listen(true, later);
        assert_eq!(done(&mut state, later), ["connect 2"]);
        assert!(!state.connected(1, (), later));
        state.failed(1, Failure::Broken, later);
        assert!(state.connected(2, (), later));
    }

    #[test]
    fn pings_come_faster_during_a_call() {
        let now = Instant::now();
        let mut state = connected(now);
        assert_eq!(jobs(&mut state, now).1, Some(now + PING_EVERY));
        let now = now + PING_EVERY;
        assert_eq!(done(&mut state, now), ["send 1 Ping"]);
        // From the ringing on, counted from the last one.
        state.heard(1, rings(CALL), now);
        done(&mut state, now);
        let now = now + PING_IN_CALL;
        assert_eq!(done(&mut state, now), ["send 1 Ping"]);
        assert_eq!(jobs(&mut state, now).1, Some(now + PING_IN_CALL));
    }

    /// Pings that are answered at once until `until`; nothing else happens.
    fn pings_until(state: &mut State<()>, number: u64, mut now: Instant, until: Instant) {
        while let Some(due) = jobs(state, now).1.filter(|due| *due <= until) {
            now = due;
            assert_eq!(done(state, now), [format!("send {number} Ping")]);
            assert!(state.heard(number, ToDevice::Pong, now));
        }
    }

    #[test]
    fn silence_breaks_the_connection_during_a_call() {
        let now = Instant::now();
        let mut state = in_call(now);
        state.media(CALL, MediaEvent::Connected, now);
        done(&mut state, now);
        // With answers it goes on.
        let last = now + secs(30);
        pings_until(&mut state, 1, now, last);
        assert_eq!(done(&mut state, last + secs(3)), ["send 1 Ping"]);
        assert_eq!(done(&mut state, last + secs(6)), ["send 1 Ping"]);
        let (words, until) = jobs(&mut state, last + secs(6));
        assert_eq!((words, until), (vec![], Some(last + secs(7))));
        let now = last + secs(7);
        assert_eq!(done(&mut state, now), ["close 1", "connect 2"]);

        // The next one is given the time the reading half allows: the server
        // may only be slow. `Welcome` comes in any case.
        assert!(state.connected(2, (), now));
        state.heard(2, ToDevice::Welcome { ringing: None }, now);
        assert_eq!(
            done(&mut state, now),
            ["take 2", "send 2 Resume", "send 2 Connected"]
        );
        for n in 1..=8 {
            assert_eq!(done(&mut state, now + secs(3 * n)), ["send 2 Ping"]);
        }
        // Its answer shows that it works, if late.
        let now = now + secs(24);
        state.heard(2, ToDevice::Resumed { call: CALL }, now);
        done(&mut state, now);
        done(&mut state, now + secs(6));
        let words = done(&mut state, now + secs(7));
        assert_eq!(words, ["close 2", "connect 3"]);
        // After a failure come the usual pauses.
        let now = now + secs(7);
        state.failed(3, Failure::Broken, now);
        assert_eq!(jobs(&mut state, now).1, Some(now + PAUSE_IN_CALL));
    }

    #[test]
    fn silence_is_no_matter_without_a_call() {
        let began = Instant::now();
        let mut state = connected(began);
        for n in 1..=3 {
            let now = began + PING_EVERY * n;
            assert_eq!(done(&mut state, now), ["send 1 Ping"]);
            assert_eq!(jobs(&mut state, now).1, Some(now + PING_EVERY));
        }
        // What was before the call does not count against the server.
        let now = began + PING_EVERY * 4 - secs(1);
        state.heard(1, rings(CALL), now);
        state.decide(Event::Decline(CALL), now);
        done(&mut state, now);
        let reason = EndReason::Declined;
        state.heard(1, ToDevice::Ended { call: CALL, reason }, now);
        let now = now + secs(9);
        assert!(state.start(OTHER, PEER, "Kim".into(), now));
        let (words, until) = jobs(&mut state, now);
        assert!(!words.contains(&"close 1".into()), "{words:?}");
        assert_eq!(until, Some(now + secs(3)));

        // Hidden and without a call there is neither a connection nor a time
        // to wait for.
        state.heard(
            1,
            ToDevice::Ended {
                call: OTHER,
                reason,
            },
            now,
        );
        state.listen(false, now);
        assert_eq!(done(&mut state, now).last().unwrap(), "close 1");
        assert_eq!(jobs(&mut state, now + secs(60)), (vec![], None));
        assert!(!state.is_busy());
    }

    #[test]
    fn start_and_accept_are_answered_soon() {
        let began = Instant::now();
        let starts = |state: &mut State<()>| {
            assert!(state.start(CALL, PEER, "Kim".into(), began));
            ("send 2 Start", ToDevice::Resumed { call: CALL })
        };
        let accepts = |state: &mut State<()>| {
            state.heard(1, rings(CALL), began);
            state.decide(Event::Answer(CALL), began);
            ("send 2 Accept", accepted(CALL))
        };
        type Way<'a> = &'a dyn Fn(&mut State<()>) -> (&'static str, ToDevice);
        for ask in [&starts as Way, &accepts] {
            // In time.
            let mut state = connected(began);
            let (_, answer) = ask(&mut state);
            done(&mut state, began);
            state.heard(1, answer, began + secs(2));
            let words = done(&mut state, began + secs(3));
            assert!(!words.contains(&"close 1".into()), "{words:?}");

            // Not at all: said again over a new connection, which is not
            // given up like that.
            let mut state = connected(began);
            let (again, answer) = ask(&mut state);
            let (_, until) = jobs(&mut state, began);
            let now = began + secs(3);
            assert_eq!(until, Some(now));
            assert_eq!(done(&mut state, now), ["close 1", "connect 2"]);
            assert!(state.connected(2, (), now));
            state.heard(2, ToDevice::Welcome { ringing: None }, now);
            assert_eq!(done(&mut state, now)[..2], ["take 2", again]);
            let late = now + secs(4);
            let words = done(&mut state, late);
            assert_eq!(words, ["send 2 Ping"]);
            assert!(state.heard(2, answer, late));
        }
    }

    #[test]
    fn a_wake_up_without_an_account_is_for_nothing() {
        let now = Instant::now();
        let mut state = State::new(now);
        state.woken(now);
        assert_eq!(jobs(&mut state, now), (vec!["nothing rings".into()], None));
        assert!(!state.is_busy());

        // There is an account, but its access is gone, as the try finds out.
        let mut state = signed_in(now);
        state.woken(now);
        assert_eq!(done(&mut state, now), ["connect 1"]);
        state.failed(1, Failure::Refused, now);
        assert_eq!(jobs(&mut state, now), (vec!["nothing rings".into()], None));
        // A server that cannot be reached may still have a call.
        state.woken(now);
        assert_eq!(done(&mut state, now), ["connect 2"]);
        state.failed(2, Failure::Broken, now);
        assert!(done(&mut state, now).is_empty());
    }

    #[test]
    fn nothing_of_a_replaced_connection_counts() {
        let now = Instant::now();
        let mut state = connected(now);
        state.network_changed(now);
        assert_eq!(done(&mut state, now), ["close 1", "connect 2"]);
        assert!(!state.heard(1, rings(CALL), now));
        assert!(state.connected(2, (), now));
        assert!(!state.heard(1, rings(CALL), now));
        state.failed(1, Failure::Broken, now);
        assert_eq!(done(&mut state, now), ["take 2"]);
        assert!(state.view(now).is_none());
        // What was still to be sent stays with its own connection.
        state.heard(2, rings(CALL), now);
        state.failed(2, Failure::Broken, now);
        let words = done(&mut state, now);
        let expected = ["send 2 Ringing", "access", "Incoming", "close 2"];
        assert_eq!(words, expected);
    }

    #[test]
    fn media_of_another_call_is_dropped() {
        let now = Instant::now();
        let mut state = in_call(now);
        state.media(OTHER, MediaEvent::Connected, now);
        assert!(done(&mut state, now).is_empty());
        state.media(CALL, MediaEvent::Connected, now);
        assert_eq!(done(&mut state, now), ["send 1 Connected", "Talking"]);
        // The access of another call, too.
        state.access(OTHER, Err(SyncError::Unreachable), now);
        let reason = EndReason::Hangup;
        state.heard(1, ToDevice::Ended { call: CALL, reason }, now);
        assert_eq!(done(&mut state, now), ["Close", "Over(Hangup)"]);
        state.media(CALL, MediaEvent::Failed, now);
        assert!(done(&mut state, now).is_empty());
    }

    #[test]
    fn a_call_ends_with_its_account() {
        let over = format!("{:?}", CallPhase::Over(CallEnd::SignedOut));
        let now = Instant::now();
        let goodbye = ["send 1 Hangup", "send 1 Resume", "Close", &over];

        // Another account: the server is told over the old connection.
        let mut state = in_call(now);
        state.scope_changed(Some(PEER), now);
        let words = done(&mut state, now);
        assert_eq!(words[..4], goodbye);
        assert_eq!(words[4..], ["close 1", "connect 2"]);

        // The same one with a new access goes on.
        let mut state = in_call(now);
        state.scope_changed(Some(ME), now);
        assert!(done(&mut state, now).is_empty());

        // The access is gone; tried again only after a long while.
        let mut state = in_call(now);
        state.access_gone(PEER, now);
        assert!(done(&mut state, now).is_empty());
        state.access_gone(ME, now);
        let (words, until) = jobs(&mut state, now);
        assert_eq!(words[..4], goodbye);
        assert_eq!(words[4..], ["close 1"]);
        assert_eq!(until, Some(now + secs(60)));
        // Signed in again, also while a try finds no access.
        state.listen(true, now);
        assert_eq!(done(&mut state, now), ["connect 2"]);
        state.scope_changed(Some(ME), now);
        state.failed(2, Failure::Refused, now);
        assert_eq!(done(&mut state, now), ["connect 3"]);

        // Signing out waits for the goodbye and lets nothing connect.
        let mut state = in_call(now);
        let (reached, _waits) = std::sync::mpsc::channel();
        assert!(state.hold(reached.clone(), now));
        let words = done(&mut state, now);
        assert_eq!(words[..4], goodbye);
        assert_eq!(words[4..], ["reached", "close 1"]);
        // There is nothing to say.
        assert!(!state.hold(reached, now));
        state.release();
        assert!(done(&mut state, now).is_empty());
        state.release();
        assert_eq!(done(&mut state, now), ["connect 2"]);
    }

    #[test]
    fn closing_says_goodbye_and_no_more() {
        let now = Instant::now();
        let mut state = in_call(now);
        state.close(now);
        let words = done(&mut state, now);
        assert_eq!(words, ["send 1 Hangup", "send 1 Resume", "over"]);
        assert!(!state.is_line(1));
        assert!(!state.heard(1, rings(OTHER), now));
        state.listen(true, now);
        state.woken(now);
        assert_eq!(done(&mut state, now), ["over"]);

        // A call that rings goes on at the other devices.
        let mut state = connected(now);
        state.heard(1, rings(CALL), now);
        done(&mut state, now);
        state.close(now);
        assert_eq!(done(&mut state, now), ["over"]);
    }
}
