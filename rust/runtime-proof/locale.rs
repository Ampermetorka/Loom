use super::{Item, Reader};
use loom_runtime::{
    environment::{Answer, FactHost, FormatBatch, Query, SystemHost, system_fields},
    model::Value,
    session::Input,
    values::{Error, Result, STATE_BYTES, Values},
};
use std::{
    fmt::Write as _,
    io::{BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Mutex,
};

pub(super) const OPCODES: &[u8] = &[
    55, 56, 57, 58, 59, 60, 66, 67, 75, 81, 82, 83, 84, 85, 86, 87, 102, 103, 106,
];
const SYMBOL_AVAILABLE: u8 = 106;
const WIRE_LIMIT: usize = STATE_BYTES * 3;

pub(super) struct LocaleHost {
    program: PathBuf,
    process: Mutex<Option<Process>>,
}

struct Process {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl LocaleHost {
    pub(super) fn configured() -> Option<Self> {
        std::env::var_os("LOOM_PROOF_LOCALE_HOST").map(|program| Self {
            program: program.into(),
            process: Mutex::new(None),
        })
    }

    fn start(&self) -> Result<Process> {
        let mut child = Command::new(&self.program)
            .arg("locale")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| Error::Unsupported("locale host executable"))?;
        let input = child.stdin.take().ok_or(Error::InvalidReference)?;
        let output = BufReader::new(child.stdout.take().ok_or(Error::InvalidReference)?);
        Ok(Process {
            child,
            input,
            output,
        })
    }
}

fn quoted(text: &mut String, prefix: &str, value: &str) {
    text.push('"');
    text.push_str(prefix);
    for ch in value.chars() {
        match ch {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\0'..='\x1f' => write!(text, "\\u{:04x}", ch as u32).unwrap(),
            _ => text.push(ch),
        }
    }
    text.push('"');
}

fn encode(value: Input<'_>, text: &mut String) -> Result<()> {
    match value {
        Input::Null => text.push_str("null"),
        Input::Int(n) => write!(text, "\"i{n}\"").unwrap(),
        Input::Double(n) => write!(text, "\"d{:x}\"", n.to_bits()).unwrap(),
        Input::Bool(b) => text.push_str(if b { "true" } else { "false" }),
        Input::Text(value) => quoted(text, "s", value),
        _ => return Err(Error::InvalidReference),
    }
    Ok(())
}

fn import(bytes: &[u8], read: &mut dyn FnMut(&[Input<'_>])) -> Result<()> {
    let mut reader = Reader {
        bytes,
        nodes: Vec::new(),
    };
    let root = reader.parse(0).map_err(|_| Error::InvalidReference)?;
    let Item::List(rows) = &reader.nodes[root].item else {
        return Err(Error::InvalidReference);
    };
    let (true, &[row]) = (reader.bytes.is_empty(), &rows[..]) else {
        return Err(Error::InvalidReference);
    };
    let Item::List(row) = &reader.nodes[row].item else {
        return Err(Error::InvalidReference);
    };
    let fields = row
        .iter()
        .map(|&field| match reader.nodes[field].item {
            Item::Scalar(input) => Ok(input),
            _ => Err(Error::InvalidReference),
        })
        .collect::<Result<Vec<_>>>()?;
    read(&fields);
    Ok(())
}

impl Process {
    fn query(&mut self, request: &[u8], read: &mut dyn FnMut(&[Input<'_>])) -> Result<()> {
        let io_error = |_| Error::Unsupported("query: the locale host stopped, build it again from this checkout");
        self.input.write_all(request).map_err(io_error)?;
        let mut size = [0; 4];
        self.output.read_exact(&mut size).map_err(io_error)?;
        let size = u32::from_le_bytes(size) as usize;
        if size > STATE_BYTES {
            return Err(Error::Limit("locale reply"));
        }
        let mut packet = vec![0; size];
        self.output.read_exact(&mut packet).map_err(io_error)?;
        import(&packet, read)
    }
}

impl FactHost for LocaleHost {
    fn resolve(&self, _: Values<'_>, _: &[Query<'_>]) -> Result<Vec<Answer<'_>>> {
        Err(Error::Unsupported("locale query"))
    }

    fn formats(&self, values: Values<'_>, queries: &[Query<'_>]) -> Result<Option<FormatBatch>> {
        let mut batch = FormatBatch::default();
        for query in queries {
            if let (SYMBOL_AVAILABLE, &[Value::String(name)]) = (query.opcode, query.arguments) {
                let mut answer = Ok(());
                self.ask(SYMBOL_AVAILABLE, &[Input::Text(values.string(name)?)], &mut |row| answer = batch.push(row))?;
                answer?;
            } else {
                system_fields(self, values, query, &mut batch)?;
            }
        }
        Ok(Some(batch))
    }
}

impl SystemHost for LocaleHost {
    fn ask(&self, question: u8, arguments: &[Input<'_>], read: &mut dyn FnMut(&[Input<'_>])) -> Result<()> {
        let mut request = format!("[[{question}");
        for &argument in arguments {
            request.push(',');
            encode(argument, &mut request)?;
        }
        request.push_str("]]\n");
        if request.len() > WIRE_LIMIT {
            return Err(Error::Limit("locale query"));
        }
        let mut slot = self.process.lock().map_err(|_| Error::InvalidReference)?;
        if slot.is_none() {
            *slot = Some(self.start()?);
        }
        let result = slot.as_mut().ok_or(Error::InvalidReference)?.query(request.as_bytes(), read);
        if result.is_err() {
            *slot = None;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_host_that_stops_without_an_answer_is_named() {
        let host = LocaleHost { program: "/usr/bin/true".into(), process: Mutex::new(None) };
        let mut process = host.start().unwrap();
        let _ = process.child.wait();
        assert!(matches!(process.query(b"[[106]]\n", &mut |_| {}), Err(Error::Unsupported(reason)) if reason.contains("locale host")));
    }

    #[test]
    fn one_row_of_scalars_is_read_and_anything_else_is_refused() {
        let mut bytes = vec![6, 1, 0, 0, 0, 6, 1, 0, 0, 0, 5, 1, 0, 0, 0, b'x'];
        assert!(import(&bytes, &mut |_| {}).is_ok());
        assert!(import(&[6, 2, 0, 0, 0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 0], &mut |_| {}).is_err());
        bytes.push(0);
        assert!(import(&bytes, &mut |_| {}).is_err());
        assert!(import(&[6, 1, 0, 0, 0, 6, 1, 0, 0, 0, 6, 0, 0, 0, 0], &mut |_| {}).is_err());
    }
}
