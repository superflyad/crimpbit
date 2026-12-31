use std::io::{self, BufRead, Read};
use std::ptr;

use lz4::liblz4::{
    LZ4F_VERSION, LZ4F_createDecompressionContext, LZ4F_decompress, LZ4F_freeDecompressionContext,
    LZ4FDecompressionContext, check_error,
};

/// Stream standard LZ4 frames while keeping any unconsumed input for the next frame.
pub struct Decoder<R> {
    input: R,
    context: LZ4FDecompressionContext,
    at_frame_boundary: bool,
}

impl<R: BufRead> Decoder<R> {
    pub fn new(input: R) -> io::Result<Self> {
        let mut decoder = Self {
            input,
            context: LZ4FDecompressionContext(ptr::null_mut()),
            at_frame_boundary: true,
        };
        // SAFETY: liblz4 initializes this writable context slot for the reported ABI version.
        check_error(unsafe {
            LZ4F_createDecompressionContext(&mut decoder.context, LZ4F_VERSION)
        })?;
        Ok(decoder)
    }
}

impl<R: BufRead> Read for Decoder<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        loop {
            let input = self.input.fill_buf()?;
            let at_eof = input.is_empty();
            if at_eof && self.at_frame_boundary {
                return Ok(0);
            }
            let mut consumed = input.len();
            let mut written = output.len();
            // SAFETY: the context is exclusively owned, and the two borrowed slices and
            // length slots remain valid for the call. Default options retain no slice pointers.
            let hint = check_error(unsafe {
                LZ4F_decompress(
                    self.context,
                    output.as_mut_ptr(),
                    &mut written,
                    input.as_ptr(),
                    &mut consumed,
                    ptr::null(),
                )
            })?;
            self.input.consume(consumed);
            self.at_frame_boundary = hint == 0;
            if written != 0 {
                return Ok(written);
            }
            if consumed == 0 && !self.at_frame_boundary {
                if at_eof {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "truncated LZ4 frame",
                    ));
                }
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LZ4 decoder made no progress",
                ));
            }
        }
    }
}

impl<R> Drop for Decoder<R> {
    fn drop(&mut self) {
        if !self.context.0.is_null() {
            // SAFETY: this object owns the context and frees it exactly once.
            unsafe { LZ4F_freeDecompressionContext(self.context) };
        }
    }
}
