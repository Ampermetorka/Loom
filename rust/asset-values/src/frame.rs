use crate::{Limits, archive, json, store};

const HEADER_BYTES: usize = 36;
const MAGIC: [u8; 4] = *b"LAS1";
const VERSION: [u8; 2] = [0, 1];
const REQUEST: u8 = 1;
const REPLY: u8 = 2;
const SUCCESS: u8 = 0;
const MALFORMED: u8 = 1;

const ARCHIVE_BYTES: usize = 16 << 20;
const ARCHIVE_REPLY_BYTES: usize = ARCHIVE_BYTES + 128 * (2 + 4 + 200) + 8;

#[derive(Clone, Copy)]
enum Operation {
    Archive,
    Json(Limits, bool, bool),
    Store(Limits, bool),
}

impl Operation {
    fn known(code: [u8; 4]) -> Option<Self> {
        Some(match u32::from_be_bytes(code) {
            1 => Self::Archive,
            3 => Self::Json(Limits::JSON, false, false),
            4 => Self::Json(Limits::WIDGET_STATE, true, false),
            5 => Self::Store(Limits::STORE_REGISTRY, false),
            6 => Self::Store(Limits::STORE_BLOB, true),
            7 => Self::Json(Limits::PLUGIN_METADATA, false, true),
            9 => Self::Json(Limits::WIDGET_CALLBACK, true, false),
            _ => return None,
        })
    }

    fn most_bytes(self) -> (usize, usize) {
        match self {
            Self::Archive => (ARCHIVE_BYTES, ARCHIVE_REPLY_BYTES),
            Self::Json(limits, ..) | Self::Store(limits, _) => (limits.input_bytes, limits.reply_bytes()),
        }
    }

    fn payload(self, input: &[u8]) -> Option<Vec<u8>> {
        match self {
            Self::Archive => archive(input),
            Self::Json(limits, requires_record, unique_keys) => json(input, limits, requires_record, unique_keys),
            Self::Store(limits, is_blob) => store(input, is_blob, limits),
        }
    }
}

struct Request<'a> {
    operation: Operation,
    code: [u8; 4],
    ids: [u8; 16],
    input: &'a [u8],
}

impl<'a> Request<'a> {
    fn read(message: &'a [u8]) -> Option<Self> {
        let (length, rest) = message.split_first_chunk::<4>()?;
        let (magic, rest) = rest.split_first_chunk::<4>()?;
        let (version, rest) = rest.split_first_chunk::<2>()?;
        let (&[kind, status], rest) = rest.split_first_chunk::<2>()?;
        let (&code, rest) = rest.split_first_chunk::<4>()?;
        let (&ids, rest) = rest.split_first_chunk::<16>()?;
        let (reserved, input) = rest.split_first_chunk::<4>()?;
        let (request_id, generation) = ids.split_at(8);
        let operation = Operation::known(code)?;
        let is_whole = *magic == MAGIC
            && *version == VERSION
            && kind == REQUEST
            && status == SUCCESS
            && request_id != [0; 8]
            && generation != [0; 8]
            && *reserved == [0; 4]
            && u32::from_be_bytes(*length) as usize == input.len()
            && (1..=operation.most_bytes().0).contains(&input.len());
        is_whole.then_some(Self { operation, code, ids, input })
    }

    fn reply(&self, status: u8, body: &[u8]) -> Vec<u8> {
        let mut reply = Vec::with_capacity(HEADER_BYTES + body.len());
        reply.extend_from_slice(&(body.len() as u32).to_be_bytes());
        reply.extend_from_slice(&MAGIC);
        reply.extend_from_slice(&VERSION);
        reply.extend_from_slice(&[REPLY, status]);
        reply.extend_from_slice(&self.code);
        reply.extend_from_slice(&self.ids);
        reply.extend_from_slice(&[0; 4]);
        reply.extend_from_slice(body);
        reply
    }
}

pub fn answer(message: &[u8]) -> Option<Vec<u8>> {
    let request = Request::read(message)?;
    let most = request.operation.most_bytes().1;
    Some(match request.operation.payload(request.input) {
        Some(payload) if (1..=most).contains(&payload.len()) => request.reply(SUCCESS, &payload),
        _ => request.reply(MALFORMED, &[]),
    })
}
