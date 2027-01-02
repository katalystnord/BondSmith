//! Answers as Ollama does, from a list, so that the copilot can be tried without any model.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct StandIn {
    pub url: String,
    asked: Receiver<serde_json::Value>,
    go: Sender<()>,
}

impl StandIn {
    /// Each question gets the next of these answers, a list of messages. With `wait`, only after
    /// [`Self::go`].
    pub fn new(answers: Vec<Vec<serde_json::Value>>, wait: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tell, asked) = channel();
        let (go, may) = channel::<()>();
        std::thread::spawn(move || {
            for answer in answers {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut from = BufReader::new(stream.try_clone().unwrap());
                let (mut line, mut long) = (String::new(), 0);
                while from.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        long = n.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut body = vec![0; long];
                from.read_exact(&mut body).unwrap();
                let _ = tell.send(serde_json::from_slice(&body).unwrap_or_default());
                if wait && may.recv().is_err() {
                    return;
                }
                let mut text: String = answer
                    .iter()
                    .map(|m| serde_json::json!({ "message": m, "done": false }).to_string() + "\n")
                    .collect();
                text += "{\"message\":{\"content\":\"\"},\"done\":true}\n";
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close";
                // Nobody listens any more when the answer was stopped.
                let _ = write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{text}", text.len());
            }
        });
        Self { url, asked, go }
    }

    #[allow(dead_code)]
    pub fn go(&self) {
        let _ = self.go.send(());
    }

    /// What it was asked, once it was.
    #[allow(dead_code)]
    pub fn asked(&self) -> serde_json::Value {
        self.asked.recv_timeout(std::time::Duration::from_secs(20)).expect("a question")
    }
}
