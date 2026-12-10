//! `Content-Length` framed JSON messages, shared by LSP (gopls) and DAP (Delve).

use std::io::{self, BufRead, Write};

use serde_json::Value;

/// Returns `None` once the stream is closed.
pub fn read_msg(reader: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; len?];
    reader.read_exact(&mut body).ok()?;
    Some(serde_json::from_slice(&body).unwrap_or(Value::Null))
}

pub fn write_msg(w: &mut impl Write, msg: &Value) -> io::Result<()> {
    let body = msg.to_string();
    write!(w, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::BufReader;

    #[test]
    fn round_trip() {
        let msg = json!({ "jsonrpc": "2.0", "method": "x", "params": { "s": "héllo" } });
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut reader = BufReader::new(buf.as_slice());
        assert_eq!(read_msg(&mut reader), Some(msg));
        assert_eq!(read_msg(&mut reader), None);
    }
}
