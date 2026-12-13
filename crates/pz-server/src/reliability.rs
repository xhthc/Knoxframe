use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use pz_protocol::{PacketId, USER_PACKET_MARKER};
use pz_raknet::{AckRange, Datagram, Frame, FrameSet, RakNetError};

const SEQUENCE_MASK: u32 = 0x00ff_ffff;
const WINDOW: usize = 512;
const ACTION_RESERVE: usize = 8;
const ACTION_CHANNEL: u8 = 1;
const RETRY_INTERVAL: Duration = Duration::from_millis(250);
const NACK_INTERVAL: Duration = Duration::from_millis(30);
const MAX_RETRIES: u8 = 8;

#[derive(Debug)]
struct Pending {
    bytes: Vec<u8>,
    sent: Instant,
    retries: u8,
}

#[derive(Debug, Default)]
pub(super) struct ReliabilityWindow {
    next: u32,
    next_message: u32,
    next_action: u32,
    next_split: u16,
    pending: HashMap<u32, Pending>,
    received: HashSet<u32>,
    received_order: VecDeque<u32>,
}

impl ReliabilityWindow {
    pub(super) fn first_receipt(&mut self, sequence: u32) -> bool {
        if !self.received.insert(sequence) {
            return false;
        }
        self.received_order.push_back(sequence);
        if self.received_order.len() > WINDOW
            && let Some(oldest) = self.received_order.pop_front()
        {
            self.received.remove(&oldest);
        }
        true
    }

    pub(super) fn send(
        &mut self,
        payload: Vec<u8>,
        mtu: u16,
        now: Instant,
    ) -> Result<Vec<Vec<u8>>, RakNetError> {
        let [id_hi, id_lo] = PacketId::NET_TIMED_ACTION.raw().to_be_bytes();
        let timed_action = payload.starts_with(&[USER_PACKET_MARKER, id_hi, id_lo]);
        let (frames, limit) = if timed_action {
            // A four-byte action rejection must bypass pending ordered world packets.
            (
                vec![Frame::reliable_ordered(
                    self.next,
                    self.next_action,
                    ACTION_CHANNEL,
                    payload,
                )],
                WINDOW + ACTION_RESERVE,
            )
        } else {
            (
                Frame::ordered_fragments(
                    mtu,
                    self.next,
                    self.next_message,
                    self.next_split,
                    payload,
                )?,
                WINDOW,
            )
        };
        if self.pending.len() + frames.len() > limit
            || (0..frames.len()).any(|i| {
                self.pending
                    .contains_key(&(self.next.wrapping_add(i as u32) & SEQUENCE_MASK))
            })
        {
            return Ok(Vec::new());
        }

        if frames.len() > 1 {
            self.next_split = self.next_split.wrapping_add(1);
        }
        let next_ordered = if timed_action {
            &mut self.next_action
        } else {
            &mut self.next_message
        };
        *next_ordered = next_ordered.wrapping_add(1) & SEQUENCE_MASK;
        let mut packets = Vec::with_capacity(frames.len());
        for frame in frames {
            let wire = Datagram::FrameSet(FrameSet::new(self.next, vec![frame])).encode()?;
            self.pending.insert(
                self.next,
                Pending {
                    bytes: wire.clone(),
                    sent: now,
                    retries: 0,
                },
            );
            self.next = self.next.wrapping_add(1) & SEQUENCE_MASK;
            packets.push(wire);
        }
        Ok(packets)
    }

    pub(super) fn ack(&mut self, ranges: &[AckRange]) {
        self.pending.retain(|seq, _| !contains(ranges, *seq));
    }

    pub(super) fn nack(&mut self, ranges: &[AckRange], now: Instant) -> Vec<Vec<u8>> {
        self.retry(now, NACK_INTERVAL, |seq| contains(ranges, seq))
    }

    pub(super) fn retry_timeouts(&mut self, now: Instant) -> Vec<Vec<u8>> {
        self.retry(now, RETRY_INTERVAL, |_| true)
    }

    fn retry(
        &mut self,
        now: Instant,
        interval: Duration,
        should_retry: impl Fn(u32) -> bool,
    ) -> Vec<Vec<u8>> {
        let mut ready = Vec::new();
        self.pending.retain(|&seq, pending| {
            if !should_retry(seq) || now.saturating_duration_since(pending.sent) < interval {
                return true;
            }
            if pending.retries == MAX_RETRIES {
                return false;
            }
            pending.retries += 1;
            pending.sent = now;
            ready.push(pending.bytes.clone());
            true
        });
        ready
    }
}

fn contains(ranges: &[AckRange], sequence: u32) -> bool {
    ranges
        .iter()
        .any(|r| (r.start()..=r.end()).contains(&sequence))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_datagram_retries_until_ack() {
        let mut window = ReliabilityWindow::default();
        let time = Instant::now();
        let bytes = window.send(vec![1, 2, 3], 1492, time).unwrap().remove(0);

        assert_eq!(
            window.nack(&[AckRange::single(1)], time + NACK_INTERVAL),
            [] as [Vec<u8>; 0]
        );
        assert_eq!(
            window.nack(&[AckRange::single(0)], time),
            [] as [Vec<u8>; 0]
        );
        assert_eq!(
            window.nack(&[AckRange::single(0)], time + NACK_INTERVAL),
            vec![bytes.clone()]
        );
        assert_eq!(
            window.retry_timeouts(time + NACK_INTERVAL + RETRY_INTERVAL),
            vec![bytes]
        );
        window.ack(&[AckRange::range(0, 10)]);
        assert_eq!(
            window.retry_timeouts(time + Duration::from_secs(1)),
            [] as [Vec<u8>; 0]
        );
    }

    #[test]
    fn fragmented_message_encodes_within_mtu_and_reassembles() {
        use pz_raknet::SplitAssembler;

        let mut window = ReliabilityWindow::default();
        let payload: Vec<u8> = (0..16_775).map(|i| i as u8).collect();
        let mtu = 1200;
        let wires = window.send(payload.clone(), mtu, Instant::now()).unwrap();
        assert!(wires.len() > 1);
        let mut assembler = SplitAssembler::new();
        let mut complete = None;
        for wire in wires.iter().rev() {
            assert!(wire.len() + 48 <= usize::from(mtu));
            let Datagram::FrameSet(set) = Datagram::decode(wire).unwrap() else {
                panic!("expected a frame set");
            };
            complete = assembler.push(&set.frames()[0]).unwrap();
        }
        assert_eq!(complete, Some(payload));
    }

    #[test]
    fn duplicates_not_dispatched_twice() {
        let mut window = ReliabilityWindow::default();
        assert!(window.first_receipt(5));
        assert!(!window.first_receipt(5));
        assert!(window.first_receipt(4));
        assert!(!window.first_receipt(4));
    }

    #[test]
    fn unacknowledged_datagrams_expire_after_bounded_retries() {
        let mut window = ReliabilityWindow::default();
        let time = Instant::now();
        assert_eq!(window.send(vec![1], 1492, time).unwrap().len(), 1);
        for attempt in 1..=u32::from(MAX_RETRIES) {
            assert_eq!(
                window.retry_timeouts(time + RETRY_INTERVAL * attempt).len(),
                1
            );
        }
        assert_eq!(
            window.retry_timeouts(time + RETRY_INTERVAL * (u32::from(MAX_RETRIES) + 1)),
            [] as [Vec<u8>; 0]
        );
        assert!(window.pending.is_empty());
    }
}
