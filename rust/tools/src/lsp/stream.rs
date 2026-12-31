use super::{
    frames::{self, Frames, Item},
    server::{self, Server},
};
use crate::{
    Value,
    protocol::{Fields, encode},
};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    sync::{Arc, Condvar, Mutex},
    thread,
};

struct Message {
    item: Item,
    key: Option<String>,
    cancelled: bool,
}

#[derive(Default)]
struct Waiting {
    messages: VecDeque<Message>,
    bytes: usize,
    closed: bool,
}

#[derive(Default)]
struct Queue {
    waiting: Mutex<Waiting>,
    ready: Condvar,
}

fn id(value: &Value) -> String {
    match value.as_str() {
        Some(s) => format!("s{s}"),
        None => format!("n{}", encode(value)),
    }
}

fn queue_body(item: &Item) -> Option<Value> {
    let Item::Message(bytes) = item else {
        return None;
    };
    // Both requests and cancellations need an "id" key. Only a Unicode escape
    // can spell it another way. Leave all other messages for the worker.
    if let Ok(text) = str::from_utf8(bytes)
        && !text.contains("\"id\"")
        && !text.contains("\\u")
    {
        return None;
    }
    server::parse(item).ok()
}

impl Queue {
    fn push(&self, item: Item) {
        let body = queue_body(&item);
        let mut waiting = self.waiting.lock().unwrap();
        if let Some(message) = &body
            && message.string("method") == Some("$/cancelRequest")
            && message.field("params").contains("id")
        {
            let key = id(message.field("params").field("id"));
            for queued in &mut waiting.messages {
                if queued.key.as_ref() == Some(&key) {
                    queued.cancelled = true
                }
            }
            return;
        }
        let bytes = match &item {
            Item::Message(b) => b.len(),
            _ => 0,
        };
        let key = body
            .as_ref()
            .filter(|m| m.contains("id") && m.contains("method"))
            .map(|m| id(m.field("id")));
        drop(body);
        while !waiting.closed
            && (waiting.messages.len() >= 1024
                || !waiting.messages.is_empty() && waiting.bytes + bytes > 32 << 20)
        {
            waiting = self.ready.wait(waiting).unwrap();
        }
        if waiting.closed {
            return;
        }
        waiting.bytes += bytes;
        waiting.messages.push_back(Message {
            item,
            key,
            cancelled: false,
        });
        self.ready.notify_all();
    }
    fn close(&self) {
        self.waiting.lock().unwrap().closed = true;
        self.ready.notify_all();
    }

    fn next(&self, block: bool) -> (Option<Message>, bool) {
        let mut waiting = self.waiting.lock().unwrap();
        while block && waiting.messages.is_empty() && !waiting.closed {
            waiting = self.ready.wait(waiting).unwrap()
        }
        let Some(msg) = waiting.messages.pop_front() else {
            return (None, waiting.closed);
        };
        if let Item::Message(b) = &msg.item {
            waiting.bytes -= b.len()
        }
        self.ready.notify_all();
        (Some(msg), false)
    }
}

pub fn serve(
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
    mut server: Server,
) -> io::Result<u8> {
    let queue = Arc::new(Queue::default());
    let reader_queue = queue.clone();
    thread::Builder::new()
        .name("loom-lsp-reader".into())
        .stack_size(1 << 20)
        .spawn(move || {
            let mut frames = Frames::default();
            let mut chunk = [0u8; 8192];
            while !frames.is_broken() {
                match input.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => frames.append(&chunk[..n], |item| reader_queue.push(item)),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            reader_queue.close();
        })?;
    let mut run = || -> io::Result<u8> {
        loop {
            let (msg, closed) = queue.next(!server.has_work());
            if closed {
                return Ok(server.exit.unwrap_or(1));
            }
            let reply = match msg {
                Some(msg) => server.handle(server::parse(&msg.item), msg.cancelled),
                None => server.work(),
            };
            if let Some(reply) = reply {
                frames::write(
                    &mut output,
                    crate::protocol::rpc(&reply, WIRE_FIELDS).as_bytes(),
                )?;
                output.flush()?
            }
            if let Some(code) = server.exit {
                return Ok(code);
            }
        }
    };
    let result = run();
    queue.close();
    result
}

const WIRE_FIELDS: &[&[&str]] = &[
    &["result", "id", "jsonrpc"],
    &["serverInfo", "capabilities"],
    &[
        "positionEncoding",
        "documentSymbolProvider",
        "textDocumentSync",
        "definitionProvider",
        "documentFormattingProvider",
        "hoverProvider",
        "completionProvider",
        "signatureHelpProvider",
        "referencesProvider",
    ],
    &["openClose", "change", "save"],
    &["triggerCharacters", "resolveProvider"],
    &["triggerCharacters", "retriggerCharacters"],
    &["start", "end"],
    &["uri", "range"],
    &["method", "params", "jsonrpc"],
    &["uri", "diagnostics"],
    &["version", "uri", "diagnostics"],
    &["range", "source", "severity", "message"],
    &["kind", "range", "selectionRange", "name"],
    &[
        "sortText",
        "textEdit",
        "detail",
        "label",
        "kind",
        "filterText",
        "data",
    ],
    &["signatures", "activeSignature", "activeParameter"],
];

#[test]
fn queue_leaves_plain_notifications_for_the_worker() {
    let change = Item::Message(
        br#"{"method":"textDocument/didChange","params":{"contentChanges":[{"text":"a\nb"}]}}"#
            .to_vec(),
    );
    assert!(queue_body(&change).is_none());
    let queue = Queue::default();
    queue.push(change);
    let msg = queue.next(false).0.unwrap();
    assert_eq!(
        server::parse(&msg.item).unwrap().string("method"),
        Some("textDocument/didChange")
    );
}

#[test]
fn queue_cancels_only_the_matching_id_even_with_escaped_keys() {
    let queue = Queue::default();
    for body in [
        r#"{"method":"a","id":12}"#,
        r#"{"method":"b","i\u0064":"12"}"#,
        r#"{"method":"$/cancelRequest","params":{"\u0069d":"12"}}"#,
    ] {
        queue.push(Item::Message(body.as_bytes().to_vec()));
    }
    let first = queue.next(false).0.unwrap();
    assert_eq!(first.key.as_deref(), Some("n12"));
    assert!(!first.cancelled);
    assert!(queue.next(false).0.unwrap().cancelled);
    assert!(queue.next(false).0.is_none());
}
