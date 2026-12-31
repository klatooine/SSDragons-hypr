//! For what changes many times a second, such as a slider being dragged: it works one
//! at a time, in another thread, and what is out of date by its turn is skipped.

use std::{
    sync::{Mutex, PoisonError},
    thread,
};

pub struct Latest<T>(Mutex<(bool, Option<T>)>);

impl<T: Send + 'static> Latest<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self(Mutex::new((false, None)))
    }

    pub fn run(&'static self, value: T, work: fn(T)) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 = Some(value);
        if std::mem::replace(&mut state.0, true) {
            return;
        }
        drop(state);
        thread::spawn(move || {
            loop {
                let next = {
                    let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                    let next = state.1.take();
                    state.0 = next.is_some();
                    next
                };
                let Some(value) = next else { return };
                work(value);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Mutex, thread, time::Duration};

    #[test]
    fn the_last_one_always_arrives() {
        static ALL: super::Latest<u32> = super::Latest::new();
        static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        for n in 0..200 {
            ALL.run(n, |n| {
                SEEN.lock().unwrap().push(n);
                thread::sleep(Duration::from_millis(5));
            });
        }
        thread::sleep(Duration::from_millis(100));
        let seen = SEEN.lock().unwrap();
        assert!(seen.len() < 50 && seen.last() == Some(&199), "{seen:?}");
    }
}
