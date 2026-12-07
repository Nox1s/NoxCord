use crate::error::GatewayError;
use flate2::{Decompress, FlushDecompress, Status};

const ZLIB_SUFFIX: [u8; 4] = [0x00, 0x00, 0xFF, 0xFF];

/// Stateful streaming zlib decompressor for Discord Gateway `compress=zlib-stream`.
pub struct ZlibStreamDecompressor {
    decompressor: Decompress,
    buffer: Vec<u8>,
}

impl Default for ZlibStreamDecompressor {
    fn default() -> Self {
        Self::new()
    }
}

impl ZlibStreamDecompressor {
    pub fn new() -> Self {
        Self {
            decompressor: Decompress::new(true),
            buffer: Vec::with_capacity(4096),
        }
    }

    pub fn reset(&mut self) {
        self.decompressor.reset(true);
        self.buffer.clear();
    }

    /// Feeds a binary WebSocket chunk. Returns `Ok(Some(payload))` once a complete
    /// zlib-stream frame (ending with `00 00 FF FF`) has been decompressed.
    pub fn push_chunk(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, GatewayError> {
        self.buffer.extend_from_slice(chunk);

        if self.buffer.len() < 4 || self.buffer[self.buffer.len() - 4..] != ZLIB_SUFFIX {
            return Ok(None);
        }

        let input = std::mem::take(&mut self.buffer);
        let mut output = Vec::with_capacity(input.len() * 4);
        let mut offset = 0usize;

        while offset < input.len() {
            let before_in = self.decompressor.total_in();
            let before_out = self.decompressor.total_out();

            let mut temp = [0u8; 4096];
            let status = self
                .decompressor
                .decompress(&input[offset..], &mut temp, FlushDecompress::Sync)
                .map_err(|e| GatewayError::Zlib(e.to_string()))?;

            let consumed = (self.decompressor.total_in() - before_in) as usize;
            let produced = (self.decompressor.total_out() - before_out) as usize;

            output.extend_from_slice(&temp[..produced]);
            offset += consumed;

            if matches!(status, Status::StreamEnd) || (consumed == 0 && produced == 0) {
                break;
            }
        }

        Ok(Some(output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compress, Compression, FlushCompress};

    #[test]
    fn zlib_stream_decompresses_fragmented_frames() {
        let mut compressor = Compress::new(Compression::default(), true);
        let msg = br#"{"op":10,"d":{"heartbeat_interval":41250}}"#;

        let mut compressed = vec![0u8; 256];
        let before = compressor.total_out();
        compressor
            .compress(msg, &mut compressed, FlushCompress::Sync)
            .expect("compress");
        let len = (compressor.total_out() - before) as usize;
        compressed.truncate(len);

        let split = compressed.len() / 2;
        let mut decompressor = ZlibStreamDecompressor::new();

        assert!(decompressor
            .push_chunk(&compressed[..split])
            .expect("part 1")
            .is_none());
        let out = decompressor
            .push_chunk(&compressed[split..])
            .expect("part 2")
            .expect("complete frame");

        assert_eq!(out, msg);
    }
}
