//! The language of the Arctis Nova 7, 7X and their relatives, as the driver of Linux and the
//! people of HeadsetControl have described it.

use std::time::Instant;

use super::{Battery, Model, Protocol, State};
use crate::hid::{Answer, PATIENCE, Problem, Wire};

pub const NOVA: Protocol = Protocol { name: "nova", interface: 3, look, sidetone, off_after, preset };

/// What they get and send is this long, with a zero in front on the way there.
const LONG: usize = 64;
const STATUS: u8 = 0xb0;

fn tell(wire: &mut dyn Wire, what: &[u8]) -> Answer<()> {
    let mut message = [0; LONG];
    message[1..=what.len()].copy_from_slice(what);
    wire.send(&message)
}

fn look(wire: &mut dyn Wire, m: &Model) -> Answer<State> {
    let mut a = [0; LONG];
    // What nobody has read is old, such as the answer to another program.
    while wire.next(&mut a, Instant::now()).is_ok() {}
    wire.send(&[0, STATUS])?;
    let until = Instant::now() + PATIENCE;
    loop {
        let n = wire.next(&mut a, until)?;
        if a[0] == STATUS && n >= 6 {
            return Ok(parse(m, &a));
        }
    }
}

fn parse(m: &Model, a: &[u8; LONG]) -> State {
    let on = a[3] != 0;
    let level = match m.battery {
        Battery::Levels => a[2].min(4) * 25,
        Battery::Percent => a[2].min(100),
    };
    State {
        name: m.name.clone(),
        on,
        battery: on.then_some(level),
        charging: matches!(a[3], 1 | 2),
        // How loud each one is, and in the middle both are at 100. From 0, only the chat, to
        // 128, only the rest.
        dial: (on && m.chatmix).then(|| (64 + (i32::from(a[5].min(100)) - i32::from(a[4].min(100))) * 64 / 100) as u8),
        sidetone: m.sidetone,
        presets: super::PRESETS.to_vec(),
        off_after: true,
    }
}

/// It has four steps.
fn sidetone(wire: &mut dyn Wire, m: &Model, level: u8) -> Answer<()> {
    tell(wire, &[0x39, (level / 32).min(3)])?;
    if m.save { tell(wire, &[0x09]) } else { Ok(()) }
}

fn off_after(wire: &mut dyn Wire, _: &Model, minutes: u8) -> Answer<()> {
    tell(wire, &[0xa3, minutes])
}

/// The ones that come with it, in decibels: flat, bass, focus and smiley.
const GAINS: [[f32; 10]; 4] = [
    [0.0; 10],
    [3.5, 5.5, 4.0, 1.0, -1.5, -1.5, -1.0, -1.0, -1.0, -1.0],
    [-5.0, -3.5, -1.0, -3.5, -2.5, 4.0, 6.0, -3.5, 0.0, 0.0],
    [3.0, 3.5, 1.5, -1.5, -4.0, -4.0, -2.5, 1.5, 3.0, 4.0],
];

fn preset(wire: &mut dyn Wire, _: &Model, which: u8) -> Answer<()> {
    let gains = GAINS.get(usize::from(which)).ok_or(Problem::Refused)?;
    let mut what = [0; 11];
    what[0] = 0x33;
    for (to, g) in what[1..].iter_mut().zip(gains) {
        // 20 is zero.
        *to = (20.0 + g) as u8;
    }
    tell(wire, &what)
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, time::Instant};

    use super::{Answer, LONG, Model, Problem, Wire, NOVA};

    #[derive(Default)]
    struct Fake {
        status: [u8; 6],
        out: VecDeque<Vec<u8>>,
        got: Vec<Vec<u8>>,
    }

    impl Wire for Fake {
        fn send(&mut self, m: &[u8]) -> Answer<()> {
            assert_eq!(m[0], 0);
            if m == [0, 0xb0] {
                // Somebody turned the volume meanwhile.
                self.out.push_back(vec![0x25, 1, 0, 0]);
                self.out.push_back(self.status.to_vec());
            } else {
                assert_eq!(m.len(), LONG);
                self.got.push(m[1..].to_vec());
            }
            Ok(())
        }

        fn next(&mut self, m: &mut [u8; 64], _: Instant) -> Answer<usize> {
            let r = self.out.pop_front().ok_or(Problem::Away)?;
            m[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
    }

    fn model(battery: &str) -> Model {
        Model::parse("x", &format!("name = \"X\"\nprotocol = \"nova\"\nids = [\"1038:2202\"]\nbattery = \"{battery}\"\nchatmix = true\nsidetone = true\n")).unwrap()
    }

    #[test]
    fn says_how_it_is() {
        // Something old, which is not the answer.
        let mut f = Fake { status: [0xb0, 3, 3, 3, 100, 100], out: [vec![0xb0, 3, 1, 1, 0, 0]].into(), ..Fake::default() };
        let s = (NOVA.look)(&mut f, &model("levels")).unwrap();
        assert_eq!((s.on, s.battery, s.charging, s.dial), (true, Some(75), false, Some(64)));
        f.status = [0xb0, 3, 83, 1, 50, 100];
        let s = (NOVA.look)(&mut f, &model("percent")).unwrap();
        assert_eq!((s.battery, s.charging, s.dial), (Some(83), true, Some(96)));
        f.status = [0xb0, 2, 4, 0, 100, 100];
        let s = (NOVA.look)(&mut f, &model("levels")).unwrap();
        assert_eq!((s.on, s.battery, s.dial), (false, None, None));
    }

    #[test]
    fn what_it_is_told() {
        let (mut f, m) = (Fake::default(), model("levels"));
        for level in [0, 48, 80, 128] {
            (NOVA.sidetone)(&mut f, &m, level).unwrap();
        }
        (NOVA.off_after)(&mut f, &m, 30).unwrap();
        (NOVA.preset)(&mut f, &m, 1).unwrap();
        assert_eq!((NOVA.preset)(&mut f, &m, 4), Err(Problem::Refused));
        let got: Vec<&[u8]> = f.got.iter().map(|m| &m[..2]).collect();
        assert_eq!(got, [[0x39, 0], [0x39, 1], [0x39, 2], [0x39, 3], [0xa3, 30], [0x33, 23]]);
        assert_eq!(f.got[5][1..12], [23, 25, 24, 21, 18, 18, 19, 19, 19, 19, 0]);
    }
}
