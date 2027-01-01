//! The notification server of the desktop (org.freedesktop.Notifications).

use std::collections::HashMap;

use iced::futures::{SinkExt, Stream, StreamExt, channel::mpsc};
use zbus::{connection, interface, object_server::SignalEmitter, zvariant::Value};

use crate::bus;

const OBJECT_PATH: &str = "/org/freedesktop/Notifications";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub urgente: bool,
    /// Milliseconds in view. `None`: until you close it.
    pub lasts: Option<u64>,
    /// Whether the application has to be told when it is clicked.
    pub answers: bool,
    /// For volume or brightness bars of other programs.
    pub fraction: Option<u8>,
}

#[derive(Debug, Clone)]
pub enum Update {
    /// The shell answers through here.
    Ready(mpsc::Sender<Reply>),
    Arrived(Notice),
    Withdrawn(u32),
}

#[derive(Debug, Clone, Copy)]
pub enum Reply {
    Clicked(u32),
    /// 1 expired, 2 the person closed it, 3 the application withdrew it.
    Closed(u32, u32),
}

struct Server {
    tx: mpsc::Sender<Update>,
    last: u32,
}

/// What some applications send to give it shape, even when told that it is not understood.
const TAGS: [&str; 14] = ["a", "b", "big", "br", "div", "em", "font", "i", "img", "p", "small", "span", "strong", "u"];

/// How long the tag at the start of the text is, if it is one: "I <3 you" has none.
fn tag(s: &str) -> Option<usize> {
    let inside = s.strip_prefix('<')?;
    let name = inside.strip_prefix('/').unwrap_or(inside);
    let name = &name[..name.find(|c: char| !c.is_ascii_alphanumeric())?];
    TAGS.iter().any(|t| t.eq_ignore_ascii_case(name)).then(|| s.find('>').map(|end| end + 1))?
}

/// No tags, odd line breaks or endless texts: anyone can write these.
fn clean(s: &str, cap: usize) -> String {
    let mut r = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some(n) = tag(rest) {
            rest = &rest[n..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            '\n' | '\t' => r.push(' '),
            c if c.is_control() => {}
            c => r.push(c),
        }
        if r.chars().count() >= cap {
            r.push('…');
            break;
        }
    }
    for (of, a) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")] {
        r = r.replace(of, a);
    }
    r.trim().to_owned()
}

#[interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn notify(&mut self, app: String, replaces: u32, _icono: String, title: String, body: String, acciones: Vec<String>, hints: HashMap<String, Value<'_>>, timeout: i32) -> u32 {
        let id = if replaces > 0 {
            replaces
        } else {
            self.last = self.last.checked_add(1).unwrap_or(1);
            self.last
        };
        let number = |k: &str| hints.get(k).and_then(|v| match v {
            Value::U8(n) => Some(i64::from(*n)),
            Value::I32(n) => Some(i64::from(*n)),
            Value::U32(n) => Some(i64::from(*n)),
            _ => None,
        });
        let urgente = number("urgency") == Some(2);
        let lasts = match timeout {
            0 => None,
            _ if urgente => None,
            n if n > 0 => Some(u64::from(n.unsigned_abs()).clamp(1500, 30_000)),
            _ => Some(6000),
        };
        let notice = Notice {
            id,
            app: clean(&app, 40),
            title: clean(&title, 120),
            body: clean(&body, 400),
            urgente,
            lasts,
            answers: acciones.chunks(2).any(|a| a[0] == "default"),
            fraction: number("value").and_then(|v| u8::try_from(v.clamp(0, 100)).ok()),
        };
        let _ = self.tx.send(Update::Arrived(notice)).await;
        id
    }

    async fn close_notification(&mut self, id: u32) {
        let _ = self.tx.send(Update::Withdrawn(id)).await;
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "actions", "persistence"]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        (drg_core::NAME, "drg", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(e: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(e: &SignalEmitter<'_>, id: u32, accion: &str) -> zbus::Result<()>;
}

async fn serve(mut tx: mpsc::Sender<Update>) -> zbus::Result<()> {
    let (emit, mut incoming) = mpsc::channel(16);
    let server = Server { tx: tx.clone(), last: 0 };
    let c = connection::Builder::session()?.serve_at(OBJECT_PATH, server)?.build().await?;
    bus::own(&c, "org.freedesktop.Notifications").await?;
    let emitter = c.object_server().interface::<_, Server>(OBJECT_PATH).await?;
    let _ = tx.send(Update::Ready(emit)).await;
    while let Some(r) = incoming.next().await {
        let e = emitter.signal_emitter();
        match r {
            Reply::Clicked(id) => {
                Server::action_invoked(e, id, "default").await?;
                Server::notification_closed(e, id, 2).await?;
            }
            Reply::Closed(id, reason) => Server::notification_closed(e, id, reason).await?,
        }
    }
    Ok(())
}

pub fn watch() -> impl Stream<Item = Update> {
    iced::stream::channel(32, async |tx| {
        if let Err(e) = serve(tx).await {
            eprintln!("Cannot serve notifications: {e}");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn untrusted_text() {
        assert_eq!(clean("<b>Hello</b>\n<a href=\"x\">world</a> &amp; &lt;me&gt;", 80), "Hello world & <me>");
        for plain in ["I <3 you, see you at 8", "a < b and c > d", "Vec<String> <me@here.com>", "<b", "ñ <", "x <b y"] {
            assert_eq!(clean(plain, 80), plain);
        }
        assert_eq!(clean("one<br/>two <IMG src=\"x\">three", 80), "onetwo three");
        assert_eq!(clean(&"a".repeat(50), 10), "aaaaaaaaaa…");
        assert_eq!(clean("\u{1b}[31mred\u{7}", 80), "[31mred");
    }
}
