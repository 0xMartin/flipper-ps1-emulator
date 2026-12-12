//! Bounded capture queues; producers never wait for a consumer.

use crossbeam_queue::ArrayQueue;
use std::sync::atomic::{AtomicU64, Ordering};

/// A bounded FIFO that evicts the oldest item on overflow.
pub struct Latest<T> {
    queue: ArrayQueue<T>,
    dropped: AtomicU64,
}

impl<T> Latest<T> {
    /// Creates a queue with a nonzero `capacity`.
    pub fn new(capacity: usize) -> Self {
        Self {
            queue: ArrayQueue::new(capacity),
            dropped: AtomicU64::new(0),
        }
    }

    /// Publishes `item`, atomically replacing the oldest on overflow.
    pub fn push(&self, item: T) {
        if self.queue.force_push(item).is_some() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Takes the oldest surviving item without waiting.
    pub fn pop(&self) -> Option<T> {
        self.queue.pop()
    }

    /// Reports the number of overflow evictions.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Discards pending items when a session ends.
    pub fn clear(&self) {
        while self.pop().is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_video_wins_and_audio_stays_bounded() {
        let video = Latest::new(1);
        for i in 0..1000 {
            video.push(i);
        }
        assert_eq!(video.pop(), Some(999));
        assert_eq!(video.pop(), None);
        assert_eq!(video.dropped(), 999);
        let audio = Latest::new(3);
        for i in 0..10 {
            audio.push(i);
        }
        assert_eq!(
            (audio.pop(), audio.pop(), audio.pop()),
            (Some(7), Some(8), Some(9))
        );
        assert_eq!(audio.dropped(), 7);
    }

    #[test]
    fn concurrent_slow_consumer_does_not_block_producer() {
        let queue = std::sync::Arc::new(Latest::new(1));
        let producer = queue.clone();
        let thread = std::thread::spawn(move || {
            for i in 0..100_000 {
                producer.push(i);
            }
        });
        thread.join().unwrap();
        assert_eq!(queue.pop(), Some(99_999));
    }
}
