//! The real waveform of an MP3, cheaply: instead of decoding the whole file, decode a few frames
//! at evenly spaced points and measure how loud each is. A five-minute track and a four-hour
//! mix both take a fraction of a second.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use rune_audio::mp3::Mp3Decoder;

/// The length in bytes of the MPEG Layer III frame whose header is `h`, with its sample rate.
fn frame(h: [u8; 4]) -> Option<(usize, u32)> {
    if h[0] != 0xff || h[1] & 0xe0 != 0xe0 || (h[1] >> 1) & 3 != 1 {
        return None;
    }
    let version = (h[1] >> 3) & 3;
    let (rate_index, bitrate_index) = (((h[2] >> 2) & 3) as usize, (h[2] >> 4) as usize);
    if version == 1 || rate_index == 3 || bitrate_index == 0 || bitrate_index == 15 {
        return None;
    }
    let padding = ((h[2] >> 1) & 1) as usize;
    let base = [44_100u32, 48_000, 32_000][rate_index];
    let (kbps, rate, scale) = if version == 3 {
        ([32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bitrate_index - 1], base, 144)
    } else {
        ([8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bitrate_index - 1], if version == 2 { base / 2 } else { base / 4 }, 72)
    };
    Some((scale * kbps * 1000 / rate as usize + padding, rate))
}

/// Where the first real frame in `chunk` starts: a header whose length leads to another header
/// of the same sample rate, which rules out stray `0xff` bytes inside the audio data.
fn sync(chunk: &[u8]) -> Option<usize> {
    (0..chunk.len().saturating_sub(4)).find(|&at| {
        let Some((len, rate)) = frame([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]]) else { return false };
        let next = at + len;
        next + 4 <= chunk.len() && frame([chunk[next], chunk[next + 1], chunk[next + 2], chunk[next + 3]]).is_some_and(|(_, r)| r == rate)
    })
}

/// `n` loudness values in 0..=1 across the file, or None if it can't be read as MP3.
pub fn peaks(path: &Path, n: usize) -> Option<Vec<f32>> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    // Skip an ID3v2 tag: "ID3", version, flags, then a 28-bit size.
    let mut head = [0u8; 10];
    file.read_exact(&mut head).ok()?;
    let start = if &head[..3] == b"ID3" { 10 + head[6..10].iter().fold(0u64, |size, &b| size << 7 | (b & 0x7f) as u64) } else { 0 };
    if len <= start + 16_384 {
        return None;
    }
    let span = len - start;
    let mut chunk = vec![0u8; 12_288];
    let mut decoder = Mp3Decoder::new();
    let mut pcm: Vec<f32> = Vec::new();
    let mut levels = Vec::with_capacity(n);
    for i in 0..n {
        let at = start + span * i as u64 / n as u64;
        file.seek(SeekFrom::Start(at)).ok()?;
        let got = file.read(&mut chunk).ok()?;
        let chunk = &chunk[..got];
        let mut level = 0.0f32;
        if let Some(mut pos) = sync(chunk) {
            decoder.reset();
            // A frame can borrow bits from the ones before it, so the first couple decoded
            // after a jump are unreliable: decode five, measure the last three.
            for nth in 0..5 {
                let Some(head) = chunk.get(pos..pos + 4) else { break };
                let Some((size, _)) = frame([head[0], head[1], head[2], head[3]]) else { break };
                let Some(bytes) = chunk.get(pos..pos + size) else { break };
                pcm.clear();
                if decoder.decode_frame(bytes, &mut pcm).is_ok() && nth >= 2 && !pcm.is_empty() {
                    let rms = (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
                    level = level.max(rms);
                }
                pos += size;
            }
        }
        levels.push(level);
    }
    let loudest = levels.iter().copied().fold(0.0f32, f32::max);
    if loudest <= 0.0 {
        return None;
    }
    Some(levels.into_iter().map(|l| (l / loudest).powf(0.8).clamp(0.04, 1.0)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_lengths_follow_the_header() {
        // MPEG-1 Layer III, 192 kbit/s, 44.1 kHz: 626 bytes, 627 with padding.
        assert_eq!(frame([0xff, 0xfb, 0xb0, 0x00]), Some((626, 44_100)));
        assert_eq!(frame([0xff, 0xfb, 0xb2, 0x00]), Some((627, 44_100)));
        // Not Layer III, a reserved rate, and no sync.
        assert_eq!(frame([0xff, 0xfd, 0xb0, 0x00]), None);
        assert_eq!(frame([0xff, 0xfb, 0xbc, 0x00]), None);
        assert_eq!(frame([0x00, 0xfb, 0xb0, 0x00]), None);
    }
}
