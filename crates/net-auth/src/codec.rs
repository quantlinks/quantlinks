//! Canonical binary reader/writer helpers for `net-auth` wire objects.

use crate::error::AuthError;

/// Maximum length of any length-prefixed field decoded from untrusted input.
pub const MAX_FIELD_LEN: usize = 65_536;

/// Appends a `u16` in big-endian order.
pub fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a `u32` in big-endian order.
pub fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a `u64` in big-endian order.
pub fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Appends a length-prefixed byte slice.
///
/// # Errors
///
/// Returns [`AuthError::InvalidEncoding`] if the value exceeds [`MAX_FIELD_LEN`].
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), AuthError> {
    let len =
        u32::try_from(bytes.len()).map_err(|_| AuthError::InvalidEncoding("field too long"))?;
    if bytes.len() > MAX_FIELD_LEN {
        return Err(AuthError::InvalidEncoding("field too long"));
    }
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Appends a length-prefixed UTF-8 string.
///
/// # Errors
///
/// Returns [`AuthError::InvalidEncoding`] if the string exceeds [`MAX_FIELD_LEN`].
pub fn put_str(out: &mut Vec<u8>, value: &str) -> Result<(), AuthError> {
    put_bytes(out, value.as_bytes())
}

/// Cursor over untrusted bytes with bounds-checked readers.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    /// Remaining bytes.
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Creates a reader over `bytes`.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns whether all bytes have been consumed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Reads an exact number of bytes.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when fewer bytes remain.
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], AuthError> {
        let (head, tail) = self
            .bytes
            .split_at_checked(len)
            .ok_or(AuthError::InvalidEncoding("truncated input"))?;
        self.bytes = tail;
        Ok(head)
    }

    /// Reads a `u8`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when no byte remains.
    pub fn u8(&mut self) -> Result<u8, AuthError> {
        let bytes = self.take(1)?;
        bytes
            .first()
            .copied()
            .ok_or(AuthError::InvalidEncoding("truncated u8"))
    }

    /// Reads a `u16`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when fewer than 2 bytes remain.
    pub fn u16(&mut self) -> Result<u16, AuthError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated u16"))?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Reads a `u32`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when fewer than 4 bytes remain.
    pub fn u32(&mut self) -> Result<u32, AuthError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated u32"))?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Reads a `u64`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when fewer than 8 bytes remain.
    pub fn u64(&mut self) -> Result<u64, AuthError> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated u64"))?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// Reads a length-prefixed byte field.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] for truncated or oversized fields.
    pub fn bytes(&mut self) -> Result<Vec<u8>, AuthError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| AuthError::InvalidEncoding("length overflow"))?;
        if len > MAX_FIELD_LEN {
            return Err(AuthError::InvalidEncoding("field too long"));
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Reads a length-prefixed UTF-8 string.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] for truncated, oversized, or
    /// invalid UTF-8 fields.
    pub fn string(&mut self) -> Result<String, AuthError> {
        let bytes = self.bytes()?;
        String::from_utf8(bytes).map_err(|_| AuthError::InvalidEncoding("invalid utf-8"))
    }

    /// Ensures no trailing bytes remain.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] when trailing bytes are present.
    pub const fn finish(self) -> Result<(), AuthError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(AuthError::InvalidEncoding("trailing bytes"))
        }
    }
}
