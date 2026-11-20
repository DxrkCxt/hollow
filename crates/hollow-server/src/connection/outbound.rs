// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::sync::Mutex;

use bytes::Bytes;
use tokio::sync::Notify;

const MAX_MESSAGES: usize = 64 * 1024;
const BYTE_BUDGET: usize = 8 * 1024 * 1024;
const RETAINED_CAPACITY: usize = 4;

struct Outbound {
    bytes: Bytes,
    charge: usize,
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Outbound>,
    pending_bytes: usize,
    closed: bool,
}

impl Queue {
    fn take_batch(&mut self, batch: &mut [Bytes]) -> (usize, usize) {
        let len = batch.len().min(self.items.len());
        let mut charge = 0;
        for (slot, message) in batch.iter_mut().zip(self.items.drain(..len)) {
            *slot = message.bytes;
            charge += message.charge;
        }
        if self.items.is_empty() && self.items.capacity() > RETAINED_CAPACITY {
            self.items.shrink_to(RETAINED_CAPACITY);
        }
        (len, charge)
    }
}

#[derive(Default)]
pub(crate) struct OutboundMailbox {
    queue: Mutex<Queue>,
    ready: Notify,
}

impl OutboundMailbox {
    pub(crate) fn try_send(&self, bytes: Bytes, payload_charge: usize) -> bool {
        let charge = payload_charge.saturating_add(size_of::<Outbound>());
        let mut queue = self.queue.lock().unwrap();
        if queue.closed
            || queue.items.len() >= MAX_MESSAGES
            || charge > BYTE_BUDGET - queue.pending_bytes
        {
            return false;
        }
        let wake = queue.items.is_empty();
        queue.items.push_back(Outbound { bytes, charge });
        queue.pending_bytes += charge;
        drop(queue);
        if wake {
            self.ready.notify_one();
        }
        true
    }

    pub(crate) async fn recv_batch(&self, batch: &mut [Bytes]) -> Option<(usize, usize)> {
        debug_assert!(!batch.is_empty());
        loop {
            {
                let mut queue = self.queue.lock().unwrap();
                if !queue.items.is_empty() {
                    return Some(queue.take_batch(batch));
                }
                if queue.closed {
                    return None;
                }
            }
            // There is one writer. notify_one retains a permit if a sender wins
            // the race between dropping the queue lock and waiting here.
            self.ready.notified().await;
        }
    }

    pub(crate) fn written(&self, charge: usize) {
        self.queue.lock().unwrap().pending_bytes -= charge;
    }

    pub(crate) fn close(&self) {
        let mut queue = self.queue.lock().unwrap();
        if !queue.closed {
            queue.closed = true;
            drop(queue);
            self.ready.notify_one();
        }
    }

    pub(crate) fn discard(&self) {
        let mut queue = self.queue.lock().unwrap();
        debug_assert!(queue.closed);
        queue.items = VecDeque::new();
        queue.pending_bytes = 0;
    }

    #[cfg(test)]
    pub(crate) fn try_recv(&self) -> Option<Bytes> {
        let mut queue = self.queue.lock().unwrap();
        let mut batch = [Bytes::new()];
        let (len, charge) = queue.take_batch(&mut batch);
        queue.pending_bytes -= charge;
        let [bytes] = batch;
        (len != 0).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn queued_and_in_flight_packets_share_one_byte_budget() {
        let mailbox = OutboundMailbox::default();
        let bytes = Bytes::from_static(b"data");
        assert!(mailbox.try_send(bytes.clone(), BYTE_BUDGET - size_of::<Outbound>()));
        let mut batch = [Bytes::new()];
        let (len, charge) = mailbox.recv_batch(&mut batch).await.unwrap();
        assert_eq!(len, 1);
        assert!(!mailbox.try_send(bytes.clone(), bytes.len()));

        mailbox.written(charge);
        assert!(mailbox.try_send(bytes.clone(), bytes.len()));
        mailbox.close();
        assert!(!mailbox.try_send(bytes.clone(), bytes.len()));
        assert_eq!(mailbox.try_recv(), Some(bytes));
        assert!(mailbox.recv_batch(&mut batch).await.is_none());
    }

    #[test]
    fn queue_keeps_packet_order_and_releases_burst_capacity() {
        let mailbox = OutboundMailbox::default();
        assert_eq!(mailbox.queue.lock().unwrap().items.capacity(), 0);
        for id in 0..16 {
            assert!(mailbox.try_send(Bytes::copy_from_slice(&[id]), 1));
        }
        for id in 0..16 {
            assert_eq!(mailbox.try_recv().unwrap().as_ref(), &[id]);
        }
        assert_eq!(
            mailbox.queue.lock().unwrap().items.capacity(),
            RETAINED_CAPACITY,
        );
    }
}
