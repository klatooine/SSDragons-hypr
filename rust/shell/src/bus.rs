//! The names the bar answers to on the session bus.

use iced::futures::StreamExt;
use zbus::{Connection, Error, Result, fdo};

/// Takes a name and keeps it. If another one has it, such as the bar that is closing during an
/// update, it waits until it is free and never takes it away: Qt only signs its tray icons up
/// again when the name appears, not when it goes straight from one owner to the next.
pub async fn own(c: &Connection, name: &'static str) -> Result<()> {
    let bus = fdo::DBusProxy::new(c).await?;
    let mut changes = bus.receive_name_owner_changed_with_args(&[(0, name)]).await?;
    loop {
        match c.request_name_with_flags(name, fdo::RequestNameFlags::DoNotQueue.into()).await {
            Err(Error::NameTaken) => {}
            other => return other.map(drop),
        }
        // It may have been let go just after asking: that change is already in the queue.
        while let Some(change) = changes.next().await {
            if change.args()?.new_owner().is_none() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        time::Duration,
    };

    use iced::futures::{StreamExt, future};
    use zbus::{block_on, connection::Builder, fdo::DBusProxy};

    const NAME: &str = "org.example.Bar";

    /// A second bar neither takes the name from the first nor is left without it afterwards.
    #[test]
    fn the_name_goes_from_one_to_the_next() {
        let Ok(mut daemon) = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
            eprintln!("There is no dbus-daemon here: not tried");
            return;
        };
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let connect = || Builder::address(address.trim()).unwrap().method_timeout(Duration::from_secs(5)).build();
        block_on(async {
            let (first, second, other) = (connect().await.unwrap(), connect().await.unwrap(), connect().await.unwrap());
            let bus = DBusProxy::new(&other).await.unwrap();
            let changes = bus.receive_name_owner_changed_with_args(&[(0, NAME)]).await.unwrap();
            super::own(&first, NAME).await.unwrap();
            let (one, two) = (first.unique_name().unwrap().to_string(), second.unique_name().unwrap().to_string());
            let close = async {
                // The second one asks meanwhile.
                while bus.get_name_owner(NAME.try_into().unwrap()).await.unwrap().as_str() != one {}
                first.release_name(NAME).await.unwrap();
            };
            let (owned, ()) = future::join(super::own(&second, NAME), close).await;
            owned.unwrap();
            let seen: Vec<String> = changes.take(3).map(|s| s.args().unwrap().new_owner().as_ref().map(ToString::to_string).unwrap_or_default()).collect().await;
            assert_eq!(seen, [one, String::new(), two]);
        });
        let _ = daemon.kill();
        let _ = daemon.wait();
    }
}
