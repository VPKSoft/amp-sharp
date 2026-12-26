//! Opening music files.

use std::{
    fs::File,
    io::{BufReader, Error, ErrorKind, Read, Result, Seek, SeekFrom},
    path::Path,
    time::Duration,
};

use rodio::{decoder::DecoderBuilder, Decoder, Source};

/// Opens a file and moves to the position in seconds.
pub fn open_file(path: &Path, position: f64) -> std::result::Result<Decoder<AudioFile>, String> {
    let mut decoder = build_decoder(path, false)?;
    if position > 0.0 {
        let target = Duration::try_from_secs_f64(position).map_err(|e| e.to_string())?;
        if decoder.try_seek(target).is_err() {
            // The accurate seek fails with some valid MP3 files.
            decoder = build_decoder(path, true)?;
            decoder.try_seek(target).map_err(|e| e.to_string())?;
        }
    }
    Ok(decoder)
}

fn build_decoder(
    path: &Path,
    coarse_seek: bool,
) -> std::result::Result<Decoder<AudioFile>, String> {
    let (file, length) = AudioFile::open(path).map_err(|e| e.to_string())?;
    let mut builder = DecoderBuilder::new()
        .with_data(file)
        .with_byte_len(length)
        .with_seekable(true)
        .with_coarse_seek(coarse_seek);
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        builder = builder.with_hint(&extension.to_lowercase());
    }
    builder.build().map_err(|e| e.to_string())
}

/// A file without its ID3v2 tags. Symphonia refuses the whole file if a tag has errors, and the
/// tags are read separately anyway.
pub struct AudioFile {
    file: BufReader<File>,
    start: u64,
}

impl AudioFile {
    /// Returns also the length without the tags.
    fn open(path: &Path) -> Result<(Self, u64)> {
        let mut file = BufReader::new(File::open(path)?);
        let length = file.get_ref().metadata()?.len();
        let mut start = 0;
        let mut header = [0; 10];
        // There can be several tags after each other.
        while file.read_exact(&mut header).is_ok() && header.starts_with(b"ID3") {
            let size = header[6..]
                .iter()
                .fold(0, |size, byte| size << 7 | u64::from(byte & 0x7f));
            let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
            if start + 10 + size + footer >= length {
                break;
            }
            start += 10 + size + footer;
            file.seek(SeekFrom::Start(start))?;
        }
        file.seek(SeekFrom::Start(start))?;
        Ok((Self { file, start }, length - start))
    }
}

impl Read for AudioFile {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.file.read(buffer)
    }
}

impl Seek for AudioFile {
    fn seek(&mut self, position: SeekFrom) -> Result<u64> {
        let position = match position {
            SeekFrom::Start(offset) => SeekFrom::Start(self.start + offset),
            other => other,
        };
        let position = self.file.seek(position)?;
        position
            .checked_sub(self.start)
            .ok_or_else(|| Error::from(ErrorKind::InvalidInput))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of a quiet 16-bit mono sound.
    fn wav() -> Vec<u8> {
        let samples: Vec<u8> = (0..8000_i32)
            .flat_map(|i| ((i % 100 * 10) as i16).to_le_bytes())
            .collect();
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + samples.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend([1, 0, 1, 0]);
        file.extend(8000_u32.to_le_bytes());
        file.extend(16000_u32.to_le_bytes());
        file.extend([2, 0, 16, 0]);
        file.extend(b"data");
        file.extend((samples.len() as u32).to_le_bytes());
        file.extend(samples);
        file
    }

    fn open(content: &[u8], position: f64) -> std::result::Result<Decoder<AudioFile>, String> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.wav");
        std::fs::write(&path, content).unwrap();
        // The folder is deleted with the test's temporary files if the file is still open.
        open_file(&path, position)
    }

    #[test]
    fn id3_tags_are_skipped() {
        let mut file = Vec::new();
        for _ in 0..2 {
            // The size is 130 = 1 * 128 + 2, and the content isn't a valid tag.
            file.extend(b"ID3\x04\x00\x00\x00\x00\x01\x02");
            file.extend([0xFF; 130]);
        }
        file.extend(wav());
        for position in [0.0, 0.5] {
            let count = open(&file, position).unwrap().count();
            let expected = 8000.0 * (1.0 - position);
            assert!(
                (count as f64 - expected).abs() < 200.0,
                "{count} at {position}"
            );
        }
    }

    #[test]
    fn damaged_files_are_errors() {
        for content in [
            &b""[..],
            b"text",
            b"ID3\x04\x00\x00\x7f\x7f\x7f\x7f",
            &wav()[..20],
        ] {
            assert!(open(content, 0.0).is_err());
        }
        assert!(open_file(Path::new("missing.mp3"), 0.0).is_err());
        assert!(open(&wav(), f64::NAN).is_ok());
        assert!(open(&wav(), f64::INFINITY).is_err());
    }
}
