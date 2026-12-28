//! X17: a model of the MQ calls CardDemo's programs make: MQOPEN, MQCLOSE,
//! MQGET, MQPUT and MQPUT1, on the local queues a session defines.
//!
//! The original's `CALL 'MQOPEN' USING ...` comes here through [`ffi`], a
//! port's through the methods of [`Cics`] below, each on the bytes of the
//! structures IBM's copybooks declare (version 1: `cics/CMQODV.cpy`,
//! `CMQMDV`, `CMQGMOV`, `CMQPMOV`). What it does follows IBM's MQ Application
//! Programming Reference; nothing has checked it against a queue manager.
//! Its choices:
//!
//! - a CICS task needs no MQCONN: the connection is 0 (MQHC_DEF_HCONN), any
//!   other is MQRC_HCONN_ERROR. The region has one queue manager (`QMGR`);
//! - a queue holds what the session puts in it (`message`) and what the
//!   programs do. Nothing else puts a message while a task runs: MQGMO_WAIT
//!   for one that is not there ends as the wait does, with
//!   MQRC_NO_MSG_AVAILABLE, and takes no time (the session's clock stands
//!   still);
//! - MQGET gives the message of the highest priority put first, or the first
//!   with the MsgId and CorrelId asked for. One longer than the buffer stays
//!   on the queue (MQRC_TRUNCATED_MSG_FAILED, a warning, with what fits in
//!   the buffer) unless MQGMO_ACCEPT_TRUNCATED_MSG is on. What the buffer
//!   held past a shorter message's end stays: the manual does not say;
//! - a syncpoint is the task's: what MQPUT puts under it (the default on
//!   z/OS) is there for others when the unit of work commits, what MQGET
//!   takes under it comes back, with BackoutCount one more, when it is
//!   backed out;
//! - messages are text in the program's own character set, so MQGMO_CONVERT
//!   changes nothing;
//! - MQPUT makes a MsgId of its own if it is given none, `CSQ MQ01` and a
//!   number; the context fields are the task's (MQPMO_DEFAULT_CONTEXT). An
//!   Expiry is kept, and does not run;
//! - after MQCLOSE the handle is -1 (MQHO_UNUSABLE_HOBJ; undefined on z/OS),
//!   and so it is after an MQOPEN that failed. The end of a task closes what
//!   it left open;
//! - a session can make the nth call of a kind fail with a reason
//!   (`fault MQGET 1 2016`): it does nothing else.
//!
//! What is left on the queues is told at the end of the session's log.

use crate::{put, show, text, Cics};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The queue manager's name.
pub const QMGR: &str = "MQ01";

/// The options a program gives, and what it is given (IBM's CMQV).
pub mod value {
    pub const CC_OK: i32 = 0;
    pub const CC_WARNING: i32 = 1;
    pub const CC_FAILED: i32 = 2;

    pub const OO_INPUT_AS_Q_DEF: i32 = 1;
    pub const OO_INPUT_SHARED: i32 = 2;
    pub const OO_INPUT_EXCLUSIVE: i32 = 4;
    pub const OO_OUTPUT: i32 = 16;
    pub const OO_SAVE_ALL_CONTEXT: i32 = 128;
    pub const OO_PASS_IDENTITY_CONTEXT: i32 = 256;
    pub const OO_PASS_ALL_CONTEXT: i32 = 512;
    pub const OO_FAIL_IF_QUIESCING: i32 = 8192;

    pub const GMO_WAIT: i32 = 1;
    pub const GMO_SYNCPOINT: i32 = 2;
    pub const GMO_NO_SYNCPOINT: i32 = 4;
    pub const GMO_ACCEPT_TRUNCATED_MSG: i32 = 64;
    pub const GMO_FAIL_IF_QUIESCING: i32 = 8192;
    pub const GMO_CONVERT: i32 = 16384;

    pub const PMO_SYNCPOINT: i32 = 2;
    pub const PMO_NO_SYNCPOINT: i32 = 4;
    pub const PMO_DEFAULT_CONTEXT: i32 = 32;
    pub const PMO_FAIL_IF_QUIESCING: i32 = 8192;

    pub const OT_Q: i32 = 1;
    pub const MT_REQUEST: i32 = 1;
    pub const MT_REPLY: i32 = 2;
    pub const MT_REPORT: i32 = 4;
    pub const MT_DATAGRAM: i32 = 8;
    pub const HO_UNUSABLE_HOBJ: i32 = -1;

    pub const RC_NONE: i32 = 0;
    pub const RC_BUFFER_LENGTH_ERROR: i32 = 2005;
    pub const RC_HCONN_ERROR: i32 = 2018;
    pub const RC_HOBJ_ERROR: i32 = 2019;
    pub const RC_MD_ERROR: i32 = 2026;
    pub const RC_MISSING_REPLY_TO_Q: i32 = 2027;
    pub const RC_MSG_TYPE_ERROR: i32 = 2029;
    pub const RC_NO_MSG_AVAILABLE: i32 = 2033;
    pub const RC_NOT_OPEN_FOR_INPUT: i32 = 2037;
    pub const RC_NOT_OPEN_FOR_OUTPUT: i32 = 2039;
    pub const RC_OBJECT_TYPE_ERROR: i32 = 2043;
    pub const RC_OD_ERROR: i32 = 2044;
    pub const RC_OPTIONS_ERROR: i32 = 2046;
    pub const RC_TRUNCATED_MSG_ACCEPTED: i32 = 2079;
    pub const RC_TRUNCATED_MSG_FAILED: i32 = 2080;
    pub const RC_UNKNOWN_OBJECT_NAME: i32 = 2085;
    pub const RC_UNKNOWN_OBJECT_Q_MGR: i32 = 2086;
    pub const RC_PMO_ERROR: i32 = 2173;
    pub const RC_GMO_ERROR: i32 = 2186;
}
use value::*;

/// CompCode and Reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct Result {
    pub comp_code: i32,
    pub reason: i32,
}

const DONE: Result = Result {
    comp_code: CC_OK,
    reason: RC_NONE,
};

fn failed(reason: i32) -> Result {
    Result {
        comp_code: CC_FAILED,
        reason,
    }
}

/// Where a structure's fields are: their offsets in version 1.
mod at {
    pub const OPTIONS: usize = 8; // of an MQGMO and an MQPMO
    pub const OD_TYPE: usize = 8;
    pub const OD_NAME: usize = 12;
    pub const OD_QMGR: usize = 60;
    pub const GMO_WAIT: usize = 12;
    pub const GMO_RESOLVED: usize = 24;
    pub const PMO_RESOLVED: usize = 32;
    pub const PMO_RESOLVED_QMGR: usize = 80;
    pub const MSG_TYPE: usize = 12;
    pub const EXPIRY: usize = 16;
    pub const ENCODING: usize = 24;
    pub const CCSID: usize = 28;
    pub const FORMAT: usize = 32;
    pub const PRIORITY: usize = 40;
    pub const PERSISTENCE: usize = 44;
    pub const MSG_ID: usize = 48;
    pub const CORREL_ID: usize = 72;
    pub const BACKOUT: usize = 96;
    pub const REPLY_TO: usize = 100;
    pub const REPLY_TO_QMGR: usize = 148;
    /// The context fields, from UserIdentifier to ApplOriginData.
    pub const CONTEXT: usize = 196;
    pub const TOKEN: usize = 208;
    pub const APPL_IDENTITY: usize = 240;
    pub const APPL_TYPE: usize = 272;
    pub const APPL_NAME: usize = 276;
    pub const PUT_DATE: usize = 304;
}

/// The lengths of the structures, version 1.
pub const OD_LEN: usize = 168;
pub const MD_LEN: usize = 324;
pub const GMO_LEN: usize = 72;
pub const PMO_LEN: usize = 128;

fn long(area: &[u8], at: usize) -> i32 {
    i32::from_be_bytes(area[at..at + 4].try_into().unwrap())
}

fn set_long(area: &mut [u8], at: usize, value: i32) {
    area[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// Whether the area is the structure, in a version MQ knows (1 to 4: only
/// version 1's fields are used).
fn is(area: &[u8], id: &[u8; 4], len: usize) -> bool {
    area.len() >= len && area[..4] == *id && (1..=4).contains(&long(area, 4))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// Anyone can get it.
    Free,
    /// Put in a unit of work that has not ended.
    Put,
    /// Got in one.
    Got,
}

/// A message on a queue: its descriptor (an MQMD, version 1) and data.
#[derive(Clone, Debug)]
pub struct Message {
    md: [u8; MD_LEN],
    data: Vec<u8>,
    held: Held,
}

impl Message {
    /// A message another application put: a request with the name of the
    /// queue its answer goes to, or a datagram without one.
    pub fn new(
        msg_type: i32,
        msg_id: &[u8],
        correl_id: &[u8],
        reply_to: &[u8],
        data: &[u8],
    ) -> Self {
        let mut md = [0; MD_LEN];
        md[..4].copy_from_slice(b"MD  ");
        set_long(&mut md, 4, 1);
        set_long(&mut md, at::MSG_TYPE, msg_type);
        set_long(&mut md, at::EXPIRY, -1);
        set_long(&mut md, at::ENCODING, 785);
        set_long(&mut md, at::CCSID, CCSID);
        md[at::FORMAT..at::PRIORITY].copy_from_slice(b"MQSTR   ");
        put(&mut md[at::MSG_ID..at::CORREL_ID], msg_id, 0);
        put(&mut md[at::CORREL_ID..at::BACKOUT], correl_id, 0);
        put(&mut md[at::REPLY_TO..at::REPLY_TO_QMGR], reply_to, b' ');
        put(&mut md[at::REPLY_TO_QMGR..at::CONTEXT], b"", b' ');
        md[at::CONTEXT..].fill(b' ');
        md[at::TOKEN..at::APPL_IDENTITY].fill(0);
        set_long(&mut md, at::APPL_TYPE, 0);
        Message {
            md,
            data: data.to_vec(),
            held: Held::Free,
        }
    }

    /// The fields the log tells: a program can set each, or use it.
    fn told(&self) -> String {
        let field = |from: usize, to: usize| show(&self.md[from..to]);
        let mut out = format!(
            "msgtype={} format={} msgid={} correlid={} replytoq={}",
            long(&self.md, at::MSG_TYPE),
            field(at::FORMAT, at::PRIORITY),
            field(at::MSG_ID, at::CORREL_ID),
            field(at::CORREL_ID, at::BACKOUT),
            show(text(&self.md[at::REPLY_TO..at::REPLY_TO_QMGR]).as_bytes()),
        );
        let _ = write!(
            out,
            " expiry={} persistence={} backout={} data={}",
            long(&self.md, at::EXPIRY),
            long(&self.md, at::PERSISTENCE),
            long(&self.md, at::BACKOUT),
            told(&self.data),
        );
        out
    }
}

/// Data for the log: without the blanks at its end, and its length.
fn told(data: &[u8]) -> String {
    let end = data.iter().rposition(|&b| b != b' ').map_or(0, |n| n + 1);
    format!("{} length={}", show(&data[..end]), data.len())
}

/// The queue manager's own character set, which MQCCSI_Q_MGR (0) stands for.
const CCSID: i32 = 500;

#[derive(Clone, Debug)]
struct Handle {
    queue: String,
    options: i32,
}

/// The region's queues, and what the task running has open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Manager {
    queues: BTreeMap<String, Vec<Message>>,
    handles: BTreeMap<i32, Handle>,
    opened: i32,
    /// The MsgIds made so far.
    made: u32,
}

impl Manager {
    pub fn new(queues: &BTreeMap<String, Vec<Message>>) -> Self {
        Manager {
            queues: queues.clone(),
            ..Manager::default()
        }
    }

    /// The task is over: what it left open is closed.
    pub fn close_all(&mut self) {
        self.handles.clear();
        self.opened = 0;
    }

    pub fn commit(&mut self) {
        for messages in self.queues.values_mut() {
            messages.retain(|m| m.held != Held::Got);
            messages.iter_mut().for_each(|m| m.held = Held::Free);
        }
    }

    pub fn back_out(&mut self) {
        for messages in self.queues.values_mut() {
            messages.retain(|m| m.held != Held::Put);
            for m in messages.iter_mut().filter(|m| m.held == Held::Got) {
                m.held = Held::Free;
                let backed_out = long(&m.md, at::BACKOUT) + 1;
                set_long(&mut m.md, at::BACKOUT, backed_out);
            }
        }
    }

    /// What is on the queues, a line for each message.
    pub fn left(&self) -> Vec<String> {
        let each = self.queues.iter();
        each.flat_map(|(name, messages)| {
            let line = move |m: &Message| format!("left on {name}: {}", m.told());
            messages.iter().map(line)
        })
        .collect()
    }

    /// The queue an MQOD names, opened with these options, or the reason not.
    fn find(&self, od: &[u8], options: i32) -> std::result::Result<String, i32> {
        if !is(od, b"OD  ", OD_LEN) {
            return Err(RC_OD_ERROR);
        }
        if long(od, at::OD_TYPE) != OT_Q {
            return Err(RC_OBJECT_TYPE_ERROR);
        }
        let input = options & (OO_INPUT_AS_Q_DEF | OO_INPUT_SHARED | OO_INPUT_EXCLUSIVE);
        let known = input
            | OO_OUTPUT
            | OO_SAVE_ALL_CONTEXT
            | OO_PASS_IDENTITY_CONTEXT
            | OO_PASS_ALL_CONTEXT
            | OO_FAIL_IF_QUIESCING;
        assert!(
            options & !known == 0,
            "MQOPEN options {options} are not in the model"
        );
        let passes = options & (OO_PASS_IDENTITY_CONTEXT | OO_PASS_ALL_CONTEXT) != 0;
        if input.count_ones() > 1
            || options & (input | OO_OUTPUT) == 0
            || (options & OO_SAVE_ALL_CONTEXT != 0 && input == 0)
            || (passes && options & OO_OUTPUT == 0)
        {
            return Err(RC_OPTIONS_ERROR);
        }
        let qmgr = text(&od[at::OD_QMGR..at::OD_QMGR + 48]);
        if !(qmgr.is_empty() || qmgr == QMGR) {
            return Err(RC_UNKNOWN_OBJECT_Q_MGR);
        }
        let name = text(&od[at::OD_NAME..at::OD_NAME + 48]);
        if self.queues.contains_key(&name) {
            Ok(name)
        } else {
            Err(RC_UNKNOWN_OBJECT_NAME)
        }
    }
}

impl Cics {
    /// The reason a session gives this call, the nth of its kind.
    fn mq_fault(&mut self, hconn: i32, call: &str) -> Option<i32> {
        let given = self.fault(call);
        (hconn != 0).then_some(RC_HCONN_ERROR).or(given)
    }

    fn mq_answer(&mut self, line: String, result: Result) -> Result {
        let Result { comp_code, reason } = result;
        self.event(format!("{line} compcode={comp_code} reason={reason}"));
        result
    }

    /// MQOPEN: `hobj` is the handle, or -1.
    pub fn mqopen(&mut self, hconn: i32, od: &[u8], options: i32, hobj: &mut i32) -> Result {
        *hobj = HO_UNUSABLE_HOBJ;
        let name = od.get(at::OD_NAME..at::OD_NAME + 48).unwrap_or_default();
        let line = format!(
            "MQOPEN queue={} options={options}",
            show(text(name).as_bytes())
        );
        if let Some(reason) = self.mq_fault(hconn, "MQOPEN") {
            return self.mq_answer(line, failed(reason));
        }
        match self.mq.find(od, options) {
            Err(reason) => self.mq_answer(line, failed(reason)),
            Ok(queue) => {
                self.mq.opened += 1;
                *hobj = self.mq.opened;
                self.mq.handles.insert(*hobj, Handle { queue, options });
                self.mq_answer(format!("{line} hobj={hobj}"), DONE)
            }
        }
    }

    /// MQCLOSE, with MQCO_NONE.
    pub fn mqclose(&mut self, hconn: i32, hobj: &mut i32, options: i32) -> Result {
        let line = format!("MQCLOSE hobj={hobj} options={options}");
        if let Some(reason) = self.mq_fault(hconn, "MQCLOSE") {
            return self.mq_answer(line, failed(reason));
        }
        assert!(
            options == 0,
            "MQCLOSE options {options} are not in the model"
        );
        if self.mq.handles.remove(hobj).is_none() {
            return self.mq_answer(line, failed(RC_HOBJ_ERROR));
        }
        *hobj = HO_UNUSABLE_HOBJ;
        self.mq_answer(line, DONE)
    }

    /// MQGET into `buffer`, which is BufferLength long; `data_length` is the
    /// message's.
    pub fn mqget(
        &mut self,
        hconn: i32,
        hobj: i32,
        md: &mut [u8],
        gmo: &mut [u8],
        buffer: &mut [u8],
        data_length: &mut i32,
    ) -> Result {
        let options = gmo
            .get(at::OPTIONS..at::OPTIONS + 4)
            .map_or(0, |b| long(b, 0));
        let mut line = format!(
            "MQGET hobj={hobj} options={options} buffer={}",
            buffer.len()
        );
        if options & GMO_WAIT != 0 && gmo.len() >= GMO_LEN {
            let _ = write!(line, " wait={}", long(gmo, at::GMO_WAIT));
        }
        if let Some(reason) = self.mq_fault(hconn, "MQGET") {
            return self.mq_answer(line, failed(reason));
        }
        let known = GMO_WAIT
            | GMO_SYNCPOINT
            | GMO_NO_SYNCPOINT
            | GMO_ACCEPT_TRUNCATED_MSG
            | GMO_FAIL_IF_QUIESCING
            | GMO_CONVERT;
        assert!(
            options & !known == 0,
            "MQGET options {options} are not in the model"
        );
        let both = GMO_SYNCPOINT | GMO_NO_SYNCPOINT;
        let inputs = OO_INPUT_AS_Q_DEF | OO_INPUT_SHARED | OO_INPUT_EXCLUSIVE;
        let handle = self.mq.handles.get(&hobj).cloned();
        let wrong = match &handle {
            None => RC_HOBJ_ERROR,
            Some(h) if h.options & inputs == 0 => RC_NOT_OPEN_FOR_INPUT,
            _ if !is(gmo, b"GMO ", GMO_LEN) => RC_GMO_ERROR,
            _ if !is(md, b"MD  ", MD_LEN) => RC_MD_ERROR,
            _ if options & both == both => RC_OPTIONS_ERROR,
            _ => RC_NONE,
        };
        let Some(handle) = handle.filter(|_| wrong == RC_NONE) else {
            return self.mq_answer(line, failed(wrong));
        };
        let wanted = |m: &Message| {
            let same = |from: usize, to: usize| {
                md[from..to].iter().all(|&b| b == 0) || md[from..to] == m.md[from..to]
            };
            m.held == Held::Free
                && same(at::MSG_ID, at::CORREL_ID)
                && same(at::CORREL_ID, at::BACKOUT)
        };
        let messages = self
            .mq
            .queues
            .get_mut(&handle.queue)
            .expect("an open queue");
        let first = messages
            .iter()
            .enumerate()
            .filter(|(_, m)| wanted(m))
            .max_by_key(|(n, m)| (long(&m.md, at::PRIORITY), std::cmp::Reverse(*n)))
            .map(|(n, _)| n);
        let Some(n) = first else {
            return self.mq_answer(line, failed(RC_NO_MSG_AVAILABLE));
        };
        let m = &mut messages[n];
        md[..MD_LEN].copy_from_slice(&m.md);
        put(
            &mut gmo[at::GMO_RESOLVED..at::GMO_RESOLVED + 48],
            handle.queue.as_bytes(),
            b' ',
        );
        *data_length = m.data.len() as i32;
        let fits = m.data.len().min(buffer.len());
        buffer[..fits].copy_from_slice(&m.data[..fits]);
        let _ = write!(line, " {}", m.told());
        let result = match (
            fits == m.data.len(),
            options & GMO_ACCEPT_TRUNCATED_MSG != 0,
        ) {
            (true, _) => DONE,
            (false, accepted) => Result {
                comp_code: CC_WARNING,
                reason: if accepted {
                    RC_TRUNCATED_MSG_ACCEPTED
                } else {
                    RC_TRUNCATED_MSG_FAILED
                },
            },
        };
        if result.reason != RC_TRUNCATED_MSG_FAILED {
            if options & GMO_NO_SYNCPOINT != 0 {
                messages.remove(n);
            } else {
                m.held = Held::Got;
            }
        }
        self.mq_answer(line, result)
    }

    /// MQPUT of `data`, which is BufferLength long.
    pub fn mqput(
        &mut self,
        hconn: i32,
        hobj: i32,
        md: &mut [u8],
        pmo: &mut [u8],
        data: &[u8],
    ) -> Result {
        let line = format!("MQPUT hobj={hobj}");
        if let Some(reason) = self.mq_fault(hconn, "MQPUT") {
            return self.mq_answer(line, failed(reason));
        }
        match self.mq.handles.get(&hobj).cloned() {
            None => self.mq_answer(line, failed(RC_HOBJ_ERROR)),
            Some(h) if h.options & OO_OUTPUT == 0 => {
                self.mq_answer(line, failed(RC_NOT_OPEN_FOR_OUTPUT))
            }
            Some(h) => self.mq_put(line, h.queue, md, pmo, data),
        }
    }

    /// MQPUT1: MQOPEN, MQPUT and MQCLOSE in one.
    pub fn mqput1(
        &mut self,
        hconn: i32,
        od: &[u8],
        md: &mut [u8],
        pmo: &mut [u8],
        data: &[u8],
    ) -> Result {
        let name = od.get(at::OD_NAME..at::OD_NAME + 48).unwrap_or_default();
        let line = format!("MQPUT1 queue={}", show(text(name).as_bytes()));
        if let Some(reason) = self.mq_fault(hconn, "MQPUT1") {
            return self.mq_answer(line, failed(reason));
        }
        match self.mq.find(od, OO_OUTPUT) {
            Err(reason) => self.mq_answer(line, failed(reason)),
            Ok(queue) => self.mq_put(line, queue, md, pmo, data),
        }
    }

    fn mq_put(
        &mut self,
        line: String,
        queue: String,
        md: &mut [u8],
        pmo: &mut [u8],
        data: &[u8],
    ) -> Result {
        if !is(pmo, b"PMO ", PMO_LEN) {
            return self.mq_answer(line, failed(RC_PMO_ERROR));
        }
        if !is(md, b"MD  ", MD_LEN) {
            return self.mq_answer(line, failed(RC_MD_ERROR));
        }
        let options = long(pmo, at::OPTIONS);
        let line = format!("{line} options={options}");
        let known = PMO_SYNCPOINT | PMO_NO_SYNCPOINT | PMO_DEFAULT_CONTEXT | PMO_FAIL_IF_QUIESCING;
        assert!(
            options & !known == 0,
            "MQPUT options {options} are not in the model"
        );
        if options & PMO_SYNCPOINT != 0 && options & PMO_NO_SYNCPOINT != 0 {
            return self.mq_answer(line, failed(RC_OPTIONS_ERROR));
        }
        let kind = long(md, at::MSG_TYPE);
        let application = 65_536..=999_999_999;
        if !([MT_REQUEST, MT_REPLY, MT_REPORT, MT_DATAGRAM].contains(&kind)
            || application.contains(&kind))
        {
            return self.mq_answer(line, failed(RC_MSG_TYPE_ERROR));
        }
        if kind == MT_REQUEST && text(&md[at::REPLY_TO..at::REPLY_TO_QMGR]).is_empty() {
            return self.mq_answer(line, failed(RC_MISSING_REPLY_TO_Q));
        }
        if md[at::MSG_ID..at::CORREL_ID].iter().all(|&b| b == 0) {
            self.mq.made += 1;
            let id = format!("CSQ {QMGR}{:016}", self.mq.made);
            put(&mut md[at::MSG_ID..at::CORREL_ID], id.as_bytes(), 0);
        }
        self.context(md);
        let resolved = &mut pmo[at::PMO_RESOLVED..at::PMO_RESOLVED + 48];
        put(resolved, queue.as_bytes(), b' ');
        let resolved = &mut pmo[at::PMO_RESOLVED_QMGR..at::PMO_RESOLVED_QMGR + 48];
        put(resolved, QMGR.as_bytes(), b' ');
        // What the message has, where the program left it to the queue or
        // the queue manager. A message is put once: it was never backed out.
        let mut sent: [u8; MD_LEN] = md[..MD_LEN].try_into().unwrap();
        for (field, unset, own) in [
            (at::CCSID, 0, CCSID),
            (at::PRIORITY, -1, 0),
            (at::PERSISTENCE, 2, 0),
        ] {
            if long(&sent, field) == unset {
                set_long(&mut sent, field, own);
            }
        }
        set_long(&mut sent, at::BACKOUT, 0);
        let message = Message {
            md: sent,
            data: data.to_vec(),
            held: if options & PMO_NO_SYNCPOINT != 0 {
                Held::Free
            } else {
                Held::Put
            },
        };
        let line = format!("{line} {}", message.told());
        let messages = self.mq.queues.get_mut(&queue).expect("a queue found");
        messages.push(message);
        self.mq_answer(line, DONE)
    }

    /// The context of a message this task puts.
    fn context(&self, md: &mut [u8]) {
        let (y, mo, d, h, mi, s) = self.session.now;
        put(&mut md[at::CONTEXT..at::TOKEN], b"CICSUSER", b' ');
        md[at::TOKEN..at::APPL_IDENTITY].fill(0);
        md[at::APPL_IDENTITY..at::APPL_TYPE].fill(b' ');
        set_long(md, at::APPL_TYPE, 1); // MQAT_CICS
        let name = format!("{:<8}{}", self.session.applid, text(self.eib.trnid()));
        put(&mut md[at::APPL_NAME..at::PUT_DATE], name.as_bytes(), b' ');
        let when = format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}00");
        put(&mut md[at::PUT_DATE..MD_LEN], when.as_bytes(), b' ');
    }
}
