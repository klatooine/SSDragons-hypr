//! What greetd and the login screen say to each other: JSON preceded by its length.
//! https://man.sr.ht/~kennylevinsen/greetd/ (greetd-ipc)

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};

use drg_core::{Failure, Res};
use serde_json::{Value, json};
use zeroize::{Zeroize, Zeroizing};

fn lost(e: impl std::fmt::Display) -> Failure {
    Failure(format!("greetd does not answer: {e}"))
}

fn ask(s: &mut UnixStream, request: &Value) -> Res<Value> {
    let mut text = request.to_string().into_bytes();
    let sent = u32::try_from(text.len()).map_err(lost).and_then(|n| s.write_all(&n.to_ne_bytes()).and_then(|()| s.write_all(&text)).map_err(lost));
    text.zeroize(); // it may be the password
    sent?;
    let mut length = [0; 4];
    s.read_exact(&mut length).map_err(lost)?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > 1 << 20 {
        return Err(lost("the message is too long"));
    }
    let mut text = vec![0; length];
    s.read_exact(&mut text).map_err(lost)?;
    serde_json::from_slice(&text).map_err(lost)
}

/// Opens the session. `Ok(false)`: the password is wrong.
pub fn log_in(mut s: UnixStream, user: &str, password: &Zeroizing<String>, command: &[String]) -> Res<bool> {
    let mut reply = ask(&mut s, &json!({ "type": "create_session", "username": user }))?;
    // PAM may say several things before and after asking for the password.
    for _ in 0..16 {
        match reply["type"].as_str() {
            Some("success") => {
                let last = ask(&mut s, &json!({ "type": "start_session", "cmd": command, "env": [] }))?;
                return if last["type"] == "success" { Ok(true) } else { Err(Failure(last["description"].as_str().unwrap_or("The session could not start").to_owned())) };
            }
            Some("auth_message") => {
                let answer = match reply["auth_message_type"].as_str() {
                    Some("secret" | "visible") => json!(password.as_str()),
                    _ => Value::Null,
                };
                reply = ask(&mut s, &json!({ "type": "post_auth_message_response", "response": answer }))?;
            }
            _ => {
                let wrong = reply["error_type"] == "auth_error";
                let _ = ask(&mut s, &json!({ "type": "cancel_session" }));
                return if wrong { Ok(false) } else { Err(Failure(reply["description"].as_str().unwrap_or("The session could not start").to_owned())) };
            }
        }
    }
    let _ = ask(&mut s, &json!({ "type": "cancel_session" }));
    Err(lost("it never stops asking"))
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    /// A greetd that asks for the password after a notice, like the real one.
    fn pretend(mut s: UnixStream) -> Vec<String> {
        let mut heard = Vec::new();
        let mut n = [0; 4];
        while s.read_exact(&mut n).is_ok() {
            let mut text = vec![0; u32::from_ne_bytes(n) as usize];
            s.read_exact(&mut text).unwrap();
            let m: Value = serde_json::from_slice(&text).unwrap();
            let kind = m["type"].as_str().unwrap().to_owned();
            let reply = match kind.as_str() {
                "create_session" => json!({ "type": "auth_message", "auth_message_type": "info", "auth_message": "hello" }),
                "post_auth_message_response" if m["response"].is_null() => json!({ "type": "auth_message", "auth_message_type": "secret", "auth_message": "Password:" }),
                "post_auth_message_response" if m["response"] == "good" => json!({ "type": "success" }),
                "post_auth_message_response" => json!({ "type": "error", "error_type": "auth_error", "description": "no" }),
                _ => json!({ "type": "success" }),
            };
            heard.push(kind);
            let reply = reply.to_string();
            s.write_all(&(reply.len() as u32).to_ne_bytes()).unwrap();
            s.write_all(reply.as_bytes()).unwrap();
        }
        heard
    }

    #[test]
    fn opens_only_with_the_right_password() {
        for (password, opens, last) in [("good", true, "start_session"), ("bad", false, "cancel_session")] {
            let (here, there) = UnixStream::pair().unwrap();
            let server = thread::spawn(move || pretend(there));
            let password = Zeroizing::new(password.to_owned());
            assert_eq!(log_in(here, "me", &password, &["Hyprland".into()]).unwrap(), opens);
            assert_eq!(server.join().unwrap().last().unwrap(), last);
        }
    }
}
