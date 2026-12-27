use crate::{Container, Error, Limits, Payload, Sound, alac::Alac, bits::Bits, pcmfile::Encoding};
use crate::{aac::Config, track::Codec};

pub fn decode_caf(input: &[u8], limits: Limits) -> Result<Payload, Error> {
    open(input, limits)?.payload(input)
}

pub(crate) fn open(input: &[u8], limits: Limits) -> Result<Sound, Error> {
    if !i64::try_from(input.len()).is_ok_and(|n| n <= limits.max_file_bytes) {
        return Err(Error::LimitExceeded);
    }
    if Container::sniff(input) != Some(Container::Caf) {
        return Err(Error::BadMagic);
    }
    let mut rest = &input[8..];
    let (mut desc, mut audio, mut cookie, mut table) = (None, None, None, None);
    while !rest.is_empty() {
        let (header, tail) = rest.split_first_chunk::<12>().ok_or(Error::Truncated)?;
        let size = u64::from_be_bytes(header[4..].try_into().map_err(|_| Error::Truncated)?);
        let id = &header[..4];
        let size = if id == b"data" && size == u64::MAX {
            tail.len()
        } else {
            u32::try_from(size).map_err(|_| Error::Truncated)? as usize
        };
        let (body, tail) = tail.split_at_checked(size).ok_or(Error::Truncated)?;
        let slot = match id {
            b"desc" => Some(&mut desc),
            b"data" => Some(&mut audio),
            b"kuki" => Some(&mut cookie),
            b"pakt" => Some(&mut table),
            _ => None,
        };
        if slot.is_some_and(|slot| slot.replace(body).is_some()) {
            return Err(Error::BadFormat);
        }
        rest = tail;
    }
    let (frequency, fields) = desc
        .and_then(|d| d.split_first_chunk::<8>())
        .ok_or(Error::BadFormat)?;
    let [format, flags, packet_bytes, packet_frames, channels, depth] = fields
        .as_chunks::<4>()
        .0
        .first_chunk::<6>()
        .ok_or(Error::BadFormat)?
        .map(u32::from_be_bytes);
    let audio = audio
        .and_then(|b| b.get(4..))
        .filter(|b| !b.is_empty())
        .ok_or(Error::BadFormat)?;
    let exact = f64::from_be_bytes(*frequency);
    if !(exact > 0.0 && exact < 9223372036854775808.0 && exact.trunc() == exact) {
        return Err(Error::BadFormat);
    }
    let rate = exact as i64;
    let format = format.to_be_bytes();
    let packet_bytes = packet_bytes as usize;
    let channels = channels as usize;
    let depth = depth as usize;
    if &format == b"lpcm" {
        let little = flags & 2 != 0;
        let width = depth / 8;
        let encoding = match (flags & 1, depth) {
            (1, 32 | 64) => Encoding::Float { width, little },
            (0, 8 | 16 | 24 | 32) => Encoding::Integer { width, little },
            _ => return Err(Error::BadFormat),
        };
        if packet_frames != 1
            || !(1..=2).contains(&channels)
            || packet_bytes != channels * width
            || !limits.allows_format(rate, channels)
            || audio.len() % packet_bytes != 0
        {
            return Err(Error::BadFormat);
        }
        let frames = audio.len() / packet_bytes;
        return encoding.open(input, audio, frames, channels, rate, limits);
    }
    let cookie = cookie.ok_or(Error::BadFormat)?;
    let table = table.ok_or(Error::BadFormat)?;
    let decoder = match &format {
        b"alac" => {
            let wrapped = cookie.len() >= 48 && &cookie[4..8] == b"frma";
            Codec::Alac(Alac::new(if wrapped { &cookie[24..] } else { cookie })?)
        }
        b"aac " => {
            let version = cookie.len() > 4 && cookie[0] == 0;
            Codec::Aac(Config::descriptor(if version {
                &cookie[4..]
            } else {
                cookie
            })?)
        }
        _ => return Err(Error::BadFormat),
    };
    let (actual_rate, actual_channels) = decoder.format();
    if actual_channels != channels || i64::from(actual_rate) != rate {
        return Err(Error::BadFormat);
    }
    let mut bits = Bits::new(table)?;
    if table.len() < 24 || bits.read(32) != 0 {
        return Err(Error::BadFormat);
    }
    let count = bits.read(32) as usize;
    if count > audio.len() / 4 {
        return Err(Error::Truncated);
    }
    let valid_high = bits.read(32);
    let valid = ((valid_high << 32) | bits.read(32)) as usize;
    let skipped = bits.signed(32);
    bits.skip(32);
    let mut packets = Vec::new();
    packets
        .try_reserve_exact(count)
        .map_err(|_| Error::LimitExceeded)?;
    let mut remaining = audio;
    for _ in 0..count {
        let mut size = packet_bytes;
        if size == 0 {
            loop {
                let byte = bits.read(8) as usize;
                size = size
                    .checked_mul(128)
                    .and_then(|n| n.checked_add(byte & 127))
                    .ok_or(Error::Truncated)?;
                if byte < 128 || size > audio.len() {
                    break;
                }
            }
        }
        bits.require(0)?;
        let (packet, tail) = remaining.split_at_checked(size).ok_or(Error::Truncated)?;
        if size < 4 {
            return Err(Error::BadFormat);
        }
        packets.push(packet);
        remaining = tail;
    }
    if valid_high >= 0x7fff_ffff || skipped < 0 {
        return Err(Error::BadFormat);
    }
    let skipped = skipped as usize;
    let end = skipped.checked_add(valid).ok_or(Error::BadFormat)?;
    decoder.open(input, packets, skipped, end, limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_32_bytes_of_a_complete_description_are_needed() {
        let mut desc = 44100f64.to_be_bytes().to_vec();
        desc.extend(b"lpcm");
        desc.extend([2u32, 4, 1, 2, 16].into_iter().flat_map(u32::to_be_bytes));
        desc.extend([0xff; 5]);
        for length in 0..=desc.len() {
            let mut file = b"caff\0\x01\0\0desc".to_vec();
            file.extend((length as u64).to_be_bytes());
            file.extend(&desc[..length]);
            file.extend(b"data");
            file.extend(8u64.to_be_bytes());
            file.extend([0, 0, 0, 0, 0, 64, 0, 128]);
            let result = decode_caf(&file, Limits::STANDARD);
            if length < 32 {
                assert_eq!(result, Err(Error::BadFormat));
            } else {
                let sound = result.unwrap();
                assert_eq!((sound.rate, sound.channels, sound.frames), (44100, 2, 1));
                assert_eq!(sound.samples, [0.5, -1.0]);
            }
        }
    }
}
