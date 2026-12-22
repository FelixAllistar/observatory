use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
};

fn launch_with_reply(status: &'static str, reply: &'static str) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let hub = Hub {
        host: listener.local_addr().unwrap().to_string(),
        token: "test-token".into(),
    };
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&socket);
        let headers: Vec<_> = reader
            .by_ref()
            .lines()
            .map(|l| l.unwrap())
            .take_while(|l| !l.is_empty())
            .collect();
        assert_eq!(headers[0], "POST /api/eval/start HTTP/1.1");
        assert!(
            headers
                .iter()
                .any(|l| l == "Authorization: Bearer test-token")
        );
        assert!(
            headers
                .iter()
                .any(|l| l == "Content-Type: application/json")
        );
        let length = headers
            .iter()
            .find_map(|l| l.strip_prefix("Content-Length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            serde_json::json!({
                "bin":"/test/puffer","run":"0000000000000001","ckpt_id":0,"extra_args":["--headless"]
            })
        );
        write!(
            socket,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        )
        .unwrap();
    });
    let result = blocking(hub.launch("0000000000000001".into(), "/test/puffer".into(), 0));
    worker.join().unwrap();
    result
}
#[test]
fn post_eval_includes_selected_checkpoint_and_reports_pid() {
    assert_eq!(
        launch_with_reply("200 OK", r#"{"pid":1234}"#).unwrap(),
        "Started PID 1234"
    );
}
#[test]
fn forbidden_launch_explains_allowlist() {
    assert!(
        launch_with_reply("403 Forbidden", "{}")
            .unwrap_err()
            .contains("--eval-allow /test/puffer")
    );
}
