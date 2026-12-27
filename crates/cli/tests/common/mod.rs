use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

pub fn cli(library: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_knowledge"));
    cmd.arg("--library")
        .arg(library)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

pub fn run(cmd: &mut Command, input: &[u8]) -> Output {
    let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

pub fn invoke(library: &Path, args: &[&str], input: &[u8]) -> Output {
    run(cli(library).args(args), input)
}

pub fn request(library: &Path, op: &str, input: Value) -> Output {
    invoke(
        library,
        &[op, "--json"],
        &serde_json::to_vec(&input).unwrap(),
    )
}

pub fn reply(output: &Output) -> Value {
    let reply: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("invalid JSON reply: {error}; {output:?}"));
    assert_eq!(reply["api_version"], 1);
    reply
}

pub fn success(output: Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    let mut reply = reply(&output);
    assert_eq!(reply["ok"], true);
    reply["result"].take()
}

pub fn failure(output: Output, code: &str) -> Value {
    assert!(!output.status.success(), "{output:?}");
    let reply = reply(&output);
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["error"]["code"], code, "{reply}");
    reply
}
