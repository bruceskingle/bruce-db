//! A line's checksum (backends.md Section 4.5): every line a store writes ends with a CRC32 of its JSON, so that a line
//! damaged on the disk, e.g. by a failing SD card, is found when it is read.

use anyhow::{anyhow, bail};

/// How a line's checksum starts, after the rest of its JSON, see seal: `,"c":"`, then 8 hex digits and `"}`.
const CHECKSUM_START: &str = ",\"c\":\"";
/// The length of a line's checksum field and the brace closing the line, `,"c":"0123abcd"}`.
const CHECKSUM_LENGTH: usize = CHECKSUM_START.len() + 8 + 2;

/// Adds a CRC32 of the line's JSON, text, as its last field, "c", in hex, so that a line damaged on the disk, e.g. with
/// a bit flipped by a failing SD card, which may still be JSON, e.g. with a digit changed, is found when it is read,
/// see check. The checksum is of the JSON as it was before it was added, so that checking it needs no serialising
/// again, only the text without it.
pub(crate) fn seal(text: &mut String) {
    let checksum = crc32(&[text.as_bytes()]);
    text.pop();
    text.push_str(&format!("{CHECKSUM_START}{checksum:08x}\"}}"));
}

/// Whether a line's text, without its newline, is as it was written, by its checksum, see seal. A line without one,
/// written before lines had them, is taken as it is; one whose checksum is itself damaged is not.
pub(crate) fn check(text: &str) -> anyhow::Result<()> {
    let length = text.len();
    let sealed = length > CHECKSUM_LENGTH
        && text.is_char_boundary(length - CHECKSUM_LENGTH)
        && text[length - CHECKSUM_LENGTH..].starts_with(CHECKSUM_START)
        && text.ends_with("\"}");
    if !sealed {
        // A checksum field near the end, but not as one is written, is a damaged one.
        let tail = &text.as_bytes()[length.saturating_sub(CHECKSUM_LENGTH + 4)..];
        if tail.windows(4).any(|window| window == b"\"c\":") {
            bail!("The line's checksum is damaged");
        }
        return Ok(());
    }
    let hex = &text[length - 10..length - 2];
    let written = u32::from_str_radix(hex, 16).map_err(|_| anyhow!("The line's checksum, {hex}, is damaged"))?;
    let json = &text[..length - CHECKSUM_LENGTH];
    let actual = crc32(&[json.as_bytes(), b"}"]);
    if actual != written {
        bail!("The line is damaged: its checksum is {written:08x}, but its text's is {actual:08x}");
    }
    Ok(())
}

/// The CRC32 (IEEE, as zip's and Ethernet's) of parts, one after another, a byte at a time with CRC_TABLE, as every
/// line read is checked, which a bit at a time made a noticeable part of reading a day of the Home Mini's readings.
pub(crate) fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        crc = (crc >> 8) ^ CRC_TABLE[((crc ^ u32::from(*byte)) & 0xff) as usize];
    }
    !crc
}

/// The CRC32 of each byte, for crc32, worked out when compiled.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
};
