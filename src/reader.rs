use crate::error::{Error, Result};

/// Bounds-checked little-endian binary reader.
///
/// `base` is the absolute file offset of `data[0]`, and is only used for
/// producing useful error offsets when reading from a sub-slice (such as a
/// block payload).
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            base: 0,
        }
    }

    pub fn new_at(data: &'a [u8], base: usize) -> Self {
        Self { data, pos: 0, base }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn abs_pos(&self) -> usize {
        self.base + self.pos
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn seek(&mut self, pos: usize) -> Result<()> {
        if pos > self.data.len() {
            return Err(Error::UnexpectedEof {
                offset: self.base + pos,
                requested: pos.saturating_sub(self.data.len()),
                available: 0,
            });
        }
        self.pos = pos;
        Ok(())
    }

    pub fn skip(&mut self, amount: usize) -> Result<()> {
        let end = self
            .pos
            .checked_add(amount)
            .ok_or_else(|| Error::invalid(self.abs_pos(), "skip length overflow"))?;
        self.seek(end)
    }

    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| Error::UnexpectedEof {
                offset: self.abs_pos(),
                requested: len,
                available: self.remaining(),
            })?;
        if end > self.data.len() {
            return Err(Error::UnexpectedEof {
                offset: self.abs_pos(),
                requested: len,
                available: self.remaining(),
            });
        }
        let bytes = &self.data[self.pos..end];
        self.pos = end;
        Ok(bytes)
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = self.read_bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_array::<1>()?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8> {
        Ok(self.read_u8()? as i8)
    }

    pub fn read_u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.read_array::<2>()?))
    }

    pub fn read_i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.read_array::<2>()?))
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.read_array::<4>()?))
    }

    /// Reads a zero-terminated UTF-8 string. Invalid UTF-8 is replaced rather
    /// than rejected, matching Furnace's lenient handling of metadata.
    pub fn read_string(&mut self) -> Result<String> {
        let start = self.pos;
        let rest = &self.data[start..];
        let Some(rel_end) = rest.iter().position(|&b| b == 0) else {
            return Err(Error::invalid(
                self.abs_pos(),
                "unterminated zero-terminated string",
            ));
        };
        let bytes = &rest[..rel_end];
        self.pos = start + rel_end + 1;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Reads a length-prefixed sub-slice and advances past it.
    pub fn read_slice(&mut self, len: usize) -> Result<&'a [u8]> {
        self.read_bytes(len)
    }

    /// Creates a reader over the next `len` bytes and advances this reader.
    pub fn read_sub_reader(&mut self, len: usize) -> Result<Reader<'a>> {
        let base = self.abs_pos();
        let slice = self.read_bytes(len)?;
        Ok(Reader::new_at(slice, base))
    }

    pub fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }
}
