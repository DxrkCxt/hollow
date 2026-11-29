// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::time::Instant;

const BUCKET_COUNT: usize = 150;
const SPARSE_CAPACITY: usize = 8;
const DENSE_RETIRE_THRESHOLD: usize = SPARSE_CAPACITY / 2;

struct Bucket {
    index: usize,
    counts: [i64; 2],
}

struct DenseHistory {
    counts: [[i64; 2]; BUCKET_COUNT],
    occupied: usize,
}

enum BucketHistory {
    Sparse(VecDeque<Bucket>),
    Dense(Box<DenseHistory>),
}

struct PacketBucket {
    interval_seconds: f64,
    interval_resolution: f64, // ms per bucket
    history: Option<BucketHistory>,
    newest: usize,
    last_bucket_time: f64, // ms
    sum_packets: i64,
    sum_bytes: i64,
    start: Instant,
}

impl PacketBucket {
    fn new(interval_seconds: f64) -> PacketBucket {
        let interval_ms = interval_seconds * 1000.0;
        PacketBucket {
            interval_seconds: interval_ms / 1000.0,
            interval_resolution: interval_ms / BUCKET_COUNT as f64,
            history: None,
            newest: 0,
            last_bucket_time: 0.0,
            sum_packets: 0,
            sum_bytes: 0,
            start: Instant::now(),
        }
    }

    fn record_packet(&mut self, bytes: i32) {
        let time_ms = self.start.elapsed().as_secs_f64() * 1000.0;
        self.record_at(time_ms, i64::from(bytes));
    }

    fn record_at(&mut self, time_ms: f64, bytes: i64) {
        let time_delta = (time_ms - self.last_bucket_time).max(0.0);
        if time_delta < self.interval_resolution || time_delta == 0.0 {
            let newest = match &mut self.history {
                Some(BucketHistory::Sparse(buckets)) => {
                    Some(&mut buckets.back_mut().unwrap().counts)
                }
                Some(BucketHistory::Dense(dense)) => Some(&mut dense.counts[self.newest]),
                None => None,
            };
            if let Some(newest) = newest {
                newest[0] += 1;
                newest[1] += bytes;
            }
            self.sum_packets += 1;
            self.sum_bytes += bytes;
            return;
        }
        let buckets_to_move = (time_delta / self.interval_resolution) as usize;

        if buckets_to_move >= BUCKET_COUNT {
            self.history = None;
            self.sum_packets = 1;
            self.sum_bytes = bytes;
            self.last_bucket_time = time_ms;
            return;
        }

        let index = (self.newest + buckets_to_move) % BUCKET_COUNT;
        let next = Bucket {
            index,
            counts: [1, bytes],
        };
        match &mut self.history {
            Some(BucketHistory::Sparse(buckets)) => {
                while buckets.front().is_some_and(|oldest| {
                    let age = (self.newest + BUCKET_COUNT - oldest.index) % BUCKET_COUNT;
                    age + buckets_to_move >= BUCKET_COUNT
                }) {
                    let [packets, bytes] = buckets.pop_front().unwrap().counts;
                    self.sum_packets -= packets;
                    self.sum_bytes -= bytes;
                }
                if buckets.len() < SPARSE_CAPACITY {
                    buckets.push_back(next);
                } else {
                    let mut counts = [[0, 0]; BUCKET_COUNT];
                    for bucket in buckets {
                        counts[bucket.index] = bucket.counts;
                    }
                    counts[index] = next.counts;
                    self.history = Some(BucketHistory::Dense(Box::new(DenseHistory {
                        counts,
                        occupied: SPARSE_CAPACITY + 1,
                    })));
                }
            }
            Some(BucketHistory::Dense(dense)) => {
                for step in 1..=buckets_to_move {
                    let expired = (self.newest + step) % BUCKET_COUNT;
                    let [packets, bytes] = std::mem::take(&mut dense.counts[expired]);
                    self.sum_packets -= packets;
                    self.sum_bytes -= bytes;
                    dense.occupied -= usize::from(packets > 0);
                }
                dense.counts[index] = next.counts;
                dense.occupied += 1;
                if dense.occupied <= DENSE_RETIRE_THRESHOLD {
                    let mut buckets = VecDeque::with_capacity(DENSE_RETIRE_THRESHOLD);
                    for step in 1..=BUCKET_COUNT {
                        let index = (index + step) % BUCKET_COUNT;
                        let counts = dense.counts[index];
                        if counts[0] > 0 {
                            buckets.push_back(Bucket { index, counts });
                        }
                    }
                    self.history = Some(BucketHistory::Sparse(buckets));
                }
            }
            None if self.sum_packets > 0 => {
                let mut buckets = VecDeque::with_capacity(DENSE_RETIRE_THRESHOLD);
                buckets.push_back(Bucket {
                    index: self.newest,
                    counts: [self.sum_packets, self.sum_bytes],
                });
                buckets.push_back(next);
                self.history = Some(BucketHistory::Sparse(buckets));
            }
            None => {}
        }

        self.newest = index;
        self.sum_packets += 1;
        self.sum_bytes += bytes;
        self.last_bucket_time += buckets_to_move as f64 * self.interval_resolution;
    }

    fn record_extra_bytes(&mut self, bytes: i64) {
        if bytes <= 0 {
            return;
        }
        let newest = match &mut self.history {
            Some(BucketHistory::Sparse(buckets)) => buckets.back_mut().map(|b| &mut b.counts),
            Some(BucketHistory::Dense(dense)) => Some(&mut dense.counts[self.newest]),
            None => None,
        };
        if let Some(newest) = newest {
            newest[1] += bytes;
        }
        self.sum_bytes += bytes;
    }

    fn current_packet_rate(&self) -> f64 {
        self.sum_packets as f64 / self.interval_seconds
    }

    fn current_packet_bytes_rate(&self) -> f64 {
        self.sum_bytes as f64 / self.interval_seconds
    }
}

pub struct TrafficLimiter {
    max_packet_size: i32,
    max_packet_rate: f64,
    max_packet_bytes_rate: f64,
    bucket: Option<PacketBucket>,
}

impl TrafficLimiter {
    pub fn new(
        max_packet_size: i32,
        interval: f64,
        max_packet_rate: f64,
        max_packet_bytes_rate: f64,
    ) -> TrafficLimiter {
        let bucket = if interval > 0.0 && (max_packet_rate > 0.0 || max_packet_bytes_rate > 0.0) {
            Some(PacketBucket::new(interval))
        } else {
            None
        };
        TrafficLimiter {
            max_packet_size,
            max_packet_rate,
            max_packet_bytes_rate,
            bucket,
        }
    }

    /// Record an inbound packet. Returns Err(reason) if the connection should be closed.
    pub fn check(&mut self, bytes: i32) -> Result<(), String> {
        if self.max_packet_size > 0 && bytes > self.max_packet_size {
            return Err(format!("large packet size ({bytes} bytes)"));
        }
        if let Some(bucket) = &mut self.bucket {
            bucket.record_packet(bytes);
            let interval_secs = bucket.interval_seconds;
            if self.max_packet_rate > 0.0 && bucket.current_packet_rate() > self.max_packet_rate {
                return Err(format!(
                    "many packets sent ({} in the last {:.1} seconds)",
                    bucket.sum_packets, interval_secs
                ));
            }
            if self.max_packet_bytes_rate > 0.0
                && bucket.current_packet_bytes_rate() > self.max_packet_bytes_rate
            {
                return Err(format!(
                    "many bytes sent ({} in the last {:.1} seconds)",
                    bucket.sum_bytes, interval_secs
                ));
            }
        }
        Ok(())
    }

    /// Charge extra bytes produced by zlib decompression without double-counting the packet.
    pub fn check_inflated(&mut self, wire_bytes: i32, inflated_bytes: i32) -> Result<(), String> {
        if self.max_packet_size > 0 && inflated_bytes > self.max_packet_size {
            return Err(format!(
                "large inflated packet size ({inflated_bytes} bytes)"
            ));
        }
        let extra = i64::from(inflated_bytes) - i64::from(wire_bytes);
        if extra <= 0 {
            return Ok(());
        }
        if let Some(bucket) = &mut self.bucket {
            bucket.record_extra_bytes(extra);
            let interval_secs = bucket.interval_seconds;
            if self.max_packet_bytes_rate > 0.0
                && bucket.current_packet_bytes_rate() > self.max_packet_bytes_rate
            {
                return Err(format!(
                    "many inflated bytes sent ({} in the last {:.1} seconds)",
                    bucket.sum_bytes, interval_secs
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_keepalives_keep_the_window_sparse() {
        let mut bucket = PacketBucket::new(7.0);
        bucket.record_at(5.0, 5);
        bucket.record_at(10.0, 7);
        assert!(bucket.history.is_none());
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (2, 12));

        bucket.record_at(15_000.0, 9);
        assert!(bucket.history.is_none());
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (1, 9));
    }

    #[test]
    fn history_expires_each_bucket_at_the_same_boundary_after_wraparound() {
        let mut bucket = PacketBucket::new(15.0);
        bucket.record_at(0.0, 10);
        bucket.record_at(100.0, 20);
        assert!(bucket.history.is_some());

        bucket.record_at(14_900.0, 30);
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (3, 60));
        bucket.record_at(15_000.0, 40);
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (3, 90));
        bucket.record_at(15_100.0, 50);
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (3, 120));

        bucket.record_at(30_100.0, 75);
        assert!(bucket.history.is_none());
        assert_eq!((bucket.sum_packets, bucket.sum_bytes), (1, 75));
    }

    #[test]
    fn sparse_and_dense_history_preserve_packet_and_byte_totals_across_rotation() {
        let mut bucket = PacketBucket::new(15.0);
        let mut packets = VecDeque::new();
        for tick in (145..=154).chain([299, 301, 303, 303, 452, 453, 603, 604]) {
            let bytes = tick + 1;
            bucket.record_at(tick as f64 * 100.0, bytes);
            packets.push_back((tick, bytes));
            while packets
                .front()
                .is_some_and(|(oldest, _)| tick - oldest >= 150)
            {
                packets.pop_front();
            }
            assert_eq!(bucket.sum_packets, packets.len() as i64, "tick {tick}");
            assert_eq!(
                bucket.sum_bytes,
                packets.iter().map(|(_, bytes)| bytes).sum::<i64>(),
                "tick {tick}",
            );
            match tick {
                145 | 603 => assert!(bucket.history.is_none()),
                146..=152 | 303 | 604 => {
                    assert!(matches!(bucket.history, Some(BucketHistory::Sparse(_))));
                }
                153..=154 | 299 | 301 => {
                    assert!(matches!(bucket.history, Some(BucketHistory::Dense(_))));
                }
                _ => {}
            }
        }
    }
}
