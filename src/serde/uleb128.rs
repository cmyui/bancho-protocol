use crate::serde::byte_sized::ByteSized;
use crate::serde::deserialize::{BinaryDeserialize, BinaryReader};
use crate::serde::serialize::{BinarySerialize, BinaryWriter};
use std::fmt::{Debug, Display, Formatter};

#[repr(transparent)]
#[allow(non_camel_case_types)]
pub struct v32(pub u32);

impl Display for v32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Debug for v32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(&self.0, f)
    }
}

impl ByteSized for v32 {
    #[inline(always)]
    fn byte_size(&self) -> usize {
        1 + (self.0 >= 0x80) as usize
            + (self.0 >= 0x4000) as usize
            + (self.0 >= 0x200000) as usize
            + (self.0 >= 0x10000000) as usize
    }
}

impl BinarySerialize for v32 {
    #[inline(always)]
    fn write_to(&self, writer: &mut BinaryWriter) {
        let v = self.0;
        if v < 0x80 {
            writer.write_byte(v as u8);
            return;
        }
        // Multi-byte: branchless computation of remaining bytes
        let len = self.byte_size();
        let buf: [u8; 5] = [
            (v & 0x7f) as u8 | 0x80,
            ((v >> 7) & 0x7f) as u8 | ((v >= 0x4000) as u8) << 7,
            ((v >> 14) & 0x7f) as u8 | ((v >= 0x200000) as u8) << 7,
            ((v >> 21) & 0x7f) as u8 | ((v >= 0x10000000) as u8) << 7,
            ((v >> 28) & 0x0f) as u8,
        ];
        writer.write_byte_slice(&buf[..len]);
    }
}

impl<'a> BinaryDeserialize<'a> for v32 {
    #[inline(always)]
    fn read_from(reader: &mut BinaryReader<'a>) -> std::io::Result<Self> {
        if reader.remaining() >= 5 {
            // Fast path: skip per-byte bounds checks
            unsafe {
                let b0 = reader.next_unchecked();
                if b0 & 0x80 == 0 { return Ok(Self(b0 as u32)); }
                let b1 = reader.next_unchecked();
                if b1 & 0x80 == 0 {
                    return Ok(Self((b0 & 0x7f) as u32 | (b1 as u32) << 7));
                }
                let b2 = reader.next_unchecked();
                if b2 & 0x80 == 0 {
                    return Ok(Self(
                        (b0 & 0x7f) as u32 | ((b1 & 0x7f) as u32) << 7 | (b2 as u32) << 14,
                    ));
                }
                let b3 = reader.next_unchecked();
                if b3 & 0x80 == 0 {
                    return Ok(Self(
                        (b0 & 0x7f) as u32
                            | ((b1 & 0x7f) as u32) << 7
                            | ((b2 & 0x7f) as u32) << 14
                            | (b3 as u32) << 21,
                    ));
                }
                let b4 = reader.next_unchecked();
                Ok(Self(
                    (b0 & 0x7f) as u32
                        | ((b1 & 0x7f) as u32) << 7
                        | ((b2 & 0x7f) as u32) << 14
                        | ((b3 & 0x7f) as u32) << 21
                        | (b4 as u32) << 28,
                ))
            }
        } else {
            // Slow path: bounds-checked reads near end of buffer
            let b0 = reader.next()?;
            if b0 & 0x80 == 0 { return Ok(Self(b0 as u32)); }
            let b1 = reader.next()?;
            if b1 & 0x80 == 0 {
                return Ok(Self((b0 & 0x7f) as u32 | (b1 as u32) << 7));
            }
            let b2 = reader.next()?;
            if b2 & 0x80 == 0 {
                return Ok(Self(
                    (b0 & 0x7f) as u32 | ((b1 & 0x7f) as u32) << 7 | (b2 as u32) << 14,
                ));
            }
            let b3 = reader.next()?;
            if b3 & 0x80 == 0 {
                return Ok(Self(
                    (b0 & 0x7f) as u32
                        | ((b1 & 0x7f) as u32) << 7
                        | ((b2 & 0x7f) as u32) << 14
                        | (b3 as u32) << 21,
                ));
            }
            let b4 = reader.next()?;
            Ok(Self(
                (b0 & 0x7f) as u32
                    | ((b1 & 0x7f) as u32) << 7
                    | ((b2 & 0x7f) as u32) << 14
                    | ((b3 & 0x7f) as u32) << 21
                    | (b4 as u32) << 28,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Display impl
    #[test]
    fn test_v32_display() {
        let v = v32(42);
        assert_eq!(format!("{}", v), "42");
    }

    // Debug impl
    #[test]
    fn test_v32_debug() {
        let v = v32(42);
        assert_eq!(format!("{:?}", v), "42");
    }

    #[test]
    fn test_v32_display_zero() {
        let v = v32(0);
        assert_eq!(format!("{}", v), "0");
    }

    #[test]
    fn test_v32_display_large() {
        let v = v32(1_000_000);
        assert_eq!(format!("{}", v), "1000000");
    }

    // ByteSized - 1 byte range (0..128)
    #[test]
    fn test_v32_byte_size_1_byte() {
        assert_eq!(v32(0).byte_size(), 1);
        assert_eq!(v32(1).byte_size(), 1);
        assert_eq!(v32(127).byte_size(), 1);
    }

    // ByteSized - 2 byte range (128..16384)
    #[test]
    fn test_v32_byte_size_2_bytes() {
        assert_eq!(v32(128).byte_size(), 2);
        assert_eq!(v32(16383).byte_size(), 2);
    }

    // ByteSized - 3 byte range (16384..2097152)
    #[test]
    fn test_v32_byte_size_3_bytes() {
        assert_eq!(v32(16384).byte_size(), 3);
        assert_eq!(v32(2097151).byte_size(), 3);
    }

    // ByteSized - 4 byte range (2097152..268435456)
    #[test]
    fn test_v32_byte_size_4_bytes() {
        assert_eq!(v32(2097152).byte_size(), 4);
        assert_eq!(v32(268435455).byte_size(), 4);
    }

    // ByteSized - 5 byte range (268435456..)
    #[test]
    fn test_v32_byte_size_5_bytes() {
        assert_eq!(v32(268435456).byte_size(), 5);
        assert_eq!(v32(u32::MAX).byte_size(), 5);
    }

    // write_to (BinarySerialize)
    #[test]
    fn test_v32_write_to_single_byte() {
        let v = v32(42);
        let bytes = v.serialize();
        assert_eq!(bytes, vec![42]);
    }

    #[test]
    fn test_v32_write_to_zero() {
        let v = v32(0);
        let bytes = v.serialize();
        assert_eq!(bytes, vec![0]);
    }

    #[test]
    fn test_v32_write_to_multi_byte() {
        let v = v32(300);
        let bytes = v.serialize();
        // 300 = 0b100101100 -> 0b0101100 | 0x80, 0b0000010
        assert_eq!(bytes, vec![0xAC, 0x02]);
    }

    #[test]
    fn test_v32_write_to_max_single_byte() {
        let v = v32(127);
        let bytes = v.serialize();
        assert_eq!(bytes, vec![127]);
    }

    #[test]
    fn test_v32_write_to_min_two_bytes() {
        let v = v32(128);
        let bytes = v.serialize();
        assert_eq!(bytes, vec![0x80, 0x01]);
    }

    // Roundtrip serialize/deserialize
    #[test]
    fn test_v32_roundtrip_zero() {
        let original = v32(0);
        let bytes = original.serialize();
        let decoded = v32::deserialize(&bytes).unwrap();
        assert_eq!(decoded.0, 0);
    }

    #[test]
    fn test_v32_roundtrip_small() {
        let original = v32(42);
        let bytes = original.serialize();
        let decoded = v32::deserialize(&bytes).unwrap();
        assert_eq!(decoded.0, 42);
    }

    #[test]
    fn test_v32_roundtrip_large() {
        let original = v32(1_000_000);
        let bytes = original.serialize();
        let decoded = v32::deserialize(&bytes).unwrap();
        assert_eq!(decoded.0, 1_000_000);
    }

    #[test]
    fn test_v32_roundtrip_max() {
        let original = v32(u32::MAX);
        let bytes = original.serialize();
        let decoded = v32::deserialize(&bytes).unwrap();
        assert_eq!(decoded.0, u32::MAX);
    }

    // Deserialize error
    #[test]
    fn test_v32_deserialize_eof() {
        let data: [u8; 0] = [];
        assert!(v32::deserialize(&data).is_err());
    }

    #[test]
    fn test_v32_deserialize_truncated_multibyte() {
        // A continuation byte (0x80 set) with no following byte
        let data = [0x80];
        assert!(v32::deserialize(&data).is_err());
    }

    // Serialized length matches byte_size
    #[test]
    fn test_v32_serialize_length_matches_byte_size() {
        for val in [0, 1, 127, 128, 16383, 16384, 2097151, 2097152, 268435455, 268435456, u32::MAX] {
            let v = v32(val);
            assert_eq!(v.serialize().len(), v.byte_size());
        }
    }
}
