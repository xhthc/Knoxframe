use crate::ProtocolError;

/// Big-Endian binary reader matching PZ `ByteBufferReader` and `GameWindow$StringUTF`.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    #[must_use]
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn read_u8(&mut self) -> Result<u8, ProtocolError> {
        let bytes = self.take(1)?;
        Ok(bytes[0])
    }

    pub fn read_bool(&mut self) -> Result<bool, ProtocolError> {
        Ok(self.read_u8()? != 0)
    }

    pub fn read_i16(&mut self) -> Result<i16, ProtocolError> {
        let arr: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(i16::from_be_bytes(arr))
    }

    pub fn read_u16(&mut self) -> Result<u16, ProtocolError> {
        let arr: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(u16::from_be_bytes(arr))
    }

    pub fn read_i32(&mut self) -> Result<i32, ProtocolError> {
        let arr: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(i32::from_be_bytes(arr))
    }

    pub fn read_u32(&mut self) -> Result<u32, ProtocolError> {
        let arr: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(u32::from_be_bytes(arr))
    }

    pub fn read_i64(&mut self) -> Result<i64, ProtocolError> {
        let arr: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(i64::from_be_bytes(arr))
    }

    pub fn read_f32(&mut self) -> Result<f32, ProtocolError> {
        let arr: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(f32::from_be_bytes(arr))
    }

    pub fn read_f64(&mut self) -> Result<f64, ProtocolError> {
        let arr: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| ProtocolError::UnexpectedEof)?;
        Ok(f64::from_be_bytes(arr))
    }

    /// Reads a PZ `StringUTF` field (`i16` Big-Endian length; `<= 0` yields empty string).
    pub fn read_utf(&mut self) -> Result<String, ProtocolError> {
        let len = self.read_i16()?;
        if len <= 0 {
            return Ok(String::new());
        }
        let raw = self.take(usize::try_from(len).map_err(|_| ProtocolError::UnexpectedEof)?)?;
        let text = std::str::from_utf8(raw).map_err(|_| ProtocolError::InvalidUtf8)?;
        Ok(text.to_owned())
    }

    #[must_use]
    pub fn read_remaining(&mut self) -> &'a [u8] {
        let slice = &self.buf[self.pos..];
        self.pos = self.buf.len();
        slice
    }

    pub(crate) fn take(&mut self, len: usize) -> Result<&'a [u8], ProtocolError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ProtocolError::UnexpectedEof)?;
        if end > self.buf.len() {
            return Err(ProtocolError::UnexpectedEof);
        }
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }
}

/// Big-Endian binary writer matching PZ `ByteBufferWriter` and `GameWindow$StringUTF`.
#[derive(Debug, Default, Clone)]
pub struct ByteWriter {
    buf: Vec<u8>,
}

impl ByteWriter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn write_i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn write_utf(&mut self, s: &str) -> Result<(), ProtocolError> {
        let len = i16::try_from(s.len()).map_err(|_| ProtocolError::StringTooLong(s.len()))?;
        self.write_i16(len);
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf_empty_and_multibyte_roundtrip() {
        let mut writer = ByteWriter::new();
        writer.write_utf("").unwrap();
        writer.write_utf("Привет Zomboid 42").unwrap();
        let bytes = writer.into_vec();

        let mut reader = ByteReader::new(&bytes);
        assert_eq!(reader.read_utf().unwrap(), "");
        assert_eq!(reader.read_utf().unwrap(), "Привет Zomboid 42");
        assert_eq!(reader.remaining(), 0);
    }
}
