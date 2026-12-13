use std::collections::VecDeque;

const MAX_BYTES: usize = 1 << 20;

/// Bounded replay buffer. Every chunk has a sequence number so a reattaching
/// frontend can skip output it has already rendered.
pub struct Buffer {
    chunks: VecDeque<(u64, Vec<u8>)>,
    bytes: usize,
    last_seq: u64,
    max: usize,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::with_max(MAX_BYTES)
    }
}

impl Buffer {
    pub fn with_max(max: usize) -> Self {
        Self { chunks: VecDeque::new(), bytes: 0, last_seq: 0, max }
    }

    pub fn push(&mut self, data: &[u8]) -> u64 {
        self.last_seq += 1;
        self.bytes += data.len();
        self.chunks.push_back((self.last_seq, data.to_vec()));
        while self.bytes > self.max && self.chunks.len() > 1 {
            if let Some((_, old)) = self.chunks.pop_front() {
                self.bytes -= old.len();
            }
        }
        self.last_seq
    }

    /// All output after `after`, concatenated, plus the last sequence included.
    pub fn since(&self, after: u64) -> (Vec<u8>, u64) {
        let data = self
            .chunks
            .iter()
            .filter(|(s, _)| *s > after)
            .flat_map(|(_, d)| d.iter().copied())
            .collect();
        (data, self.last_seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_only_unseen_output() {
        let mut b = Buffer::default();
        b.push(b"ab");
        let s = b.push(b"cd");
        b.push(b"ef");
        assert_eq!(b.since(0), (b"abcdef".to_vec(), 3));
        assert_eq!(b.since(s), (b"ef".to_vec(), 3));
    }

    #[test]
    fn drops_oldest_when_full() {
        let mut b = Buffer::with_max(4);
        b.push(b"aaa");
        b.push(b"bbb");
        assert_eq!(b.since(0).0, b"bbb".to_vec());
    }
}
