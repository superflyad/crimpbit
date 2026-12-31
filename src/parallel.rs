use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use anyhow::{Context, Result, anyhow, ensure};
use crc32fast::Hasher;
use zlib_rs::{Deflate, DeflateFlush, Status, compress_bound};

const WINDOW_SIZE: usize = 32 * 1024;
const GZIP_HEADER: [u8; 10] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
// A byte-aligned final DEFLATE block with an end-of-block code and no literals.
const EMPTY_FINAL_BLOCK: [u8; 2] = [0x03, 0x00];

struct Chunk {
    input: Vec<u8>,
    input_len: usize,
    history: Vec<u8>,
    output: Vec<u8>,
}

impl Chunk {
    fn new(block_size: usize) -> Self {
        Self {
            input: vec![0; block_size],
            input_len: 0,
            history: Vec::with_capacity(WINDOW_SIZE),
            // The complete-stream bound, with additional room for the sync flush.
            output: vec![0; compress_bound(block_size) + 64],
        }
    }

    fn fill(&mut self, reader: &mut impl Read, previous: &mut Vec<u8>) -> io::Result<bool> {
        self.input_len = 0;
        while self.input_len < self.input.len() {
            match reader.read(&mut self.input[self.input_len..]) {
                Ok(0) => break,
                Ok(count) => self.input_len += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        if self.input_len == 0 {
            return Ok(false);
        }

        self.history.clear();
        self.history.extend_from_slice(previous);
        previous.clear();
        previous.extend_from_slice(
            &self.input[self.input_len.saturating_sub(WINDOW_SIZE)..self.input_len],
        );
        Ok(true)
    }

    fn encode(mut self, compressor: &mut Deflate) -> Result<Encoded> {
        let input = &self.input[..self.input_len];
        compressor.reset();
        if !self.history.is_empty() {
            compressor
                .set_dictionary(&self.history)
                .map_err(|error| anyhow!("could not seed DEFLATE history: {}", error.as_str()))?;
        }
        let status = compressor
            .compress(input, &mut self.output, DeflateFlush::SyncFlush)
            .map_err(|error| anyhow!("could not compress DEFLATE chunk: {}", error.as_str()))?;
        let output_len = compressor.total_out() as usize;
        ensure!(
            status == Status::Ok
                && compressor.total_in() == self.input_len as u64
                && output_len < self.output.len(),
            "parallel DEFLATE chunk did not fit its output buffer"
        );
        let mut checksum = Hasher::new();
        checksum.update(input);
        Ok(Encoded {
            chunk: self,
            output_len,
            checksum,
        })
    }
}

struct Encoded {
    chunk: Chunk,
    output_len: usize,
    checksum: Hasher,
}

struct Worker {
    input: SyncSender<Chunk>,
    completed: Receiver<Result<Encoded>>,
}

impl Worker {
    fn start<'scope>(scope: &'scope thread::Scope<'scope, '_>, level: u32) -> io::Result<Self> {
        let (input, work) = sync_channel::<Chunk>(1);
        let (finished, completed) = sync_channel(1);
        thread::Builder::new().spawn_scoped(scope, move || {
            let mut compressor = Deflate::new(level as i32, false, 15);
            while let Ok(chunk) = work.recv() {
                if finished.send(chunk.encode(&mut compressor)).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { input, completed })
    }

    fn submit(&self, chunk: Chunk) -> Result<()> {
        self.input
            .send(chunk)
            .map_err(|_| anyhow!("parallel gzip worker stopped before accepting a chunk"))
    }
}

pub fn compress(
    mut input: impl Read,
    mut output: impl Write,
    level: u32,
    threads: usize,
    block_size: usize,
) -> Result<()> {
    output.write_all(&GZIP_HEADER)?;
    let mut checksum = Hasher::new();
    let mut input_size = 0_u32;

    thread::scope(|scope| -> Result<()> {
        let workers = (0..threads)
            .map(|_| Worker::start(scope, level))
            .collect::<io::Result<Vec<_>>>()
            .context("could not start parallel gzip workers")?;
        let mut previous = Vec::with_capacity(WINDOW_SIZE);
        let mut pending = VecDeque::with_capacity(threads);
        let mut at_eof = false;

        // Each worker owns at most one chunk. Reuse it only after writing its output.
        for worker in &workers {
            let mut chunk = Chunk::new(block_size);
            if !chunk.fill(&mut input, &mut previous)? {
                at_eof = true;
                break;
            }
            worker.submit(chunk)?;
            pending.push_back(worker);
        }

        while let Some(worker) = pending.pop_front() {
            let Encoded {
                mut chunk,
                output_len,
                checksum: chunk_checksum,
            } = worker
                .completed
                .recv()
                .context("parallel gzip worker stopped")??;
            output.write_all(&chunk.output[..output_len])?;
            checksum.combine(&chunk_checksum);
            input_size = input_size.wrapping_add(chunk.input_len as u32);

            if !at_eof {
                if chunk.fill(&mut input, &mut previous)? {
                    worker.submit(chunk)?;
                    pending.push_back(worker);
                } else {
                    at_eof = true;
                }
            }
        }
        Ok(())
    })?;

    // Each sync flush leaves the member byte-aligned with its end flag clear.
    output.write_all(&EMPTY_FINAL_BLOCK)?;
    output.write_all(&checksum.finalize().to_le_bytes())?;
    output.write_all(&input_size.to_le_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuts_down_workers_when_writing_a_chunk_fails() {
        struct FailAfterHeader(bool);

        impl Write for FailAfterHeader {
            fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
                if self.0 {
                    return Err(io::Error::other("simulated storage failure"));
                }
                self.0 = true;
                Ok(buffer.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let input = vec![42; WINDOW_SIZE * 8];
        let error =
            compress(input.as_slice(), FailAfterHeader(false), 6, 4, WINDOW_SIZE).unwrap_err();
        assert_eq!(error.to_string(), "simulated storage failure");
    }
}
