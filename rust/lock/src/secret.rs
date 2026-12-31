//! The password while it is typed: a piece of memory that never moves and is
//! wiped when it is used or on exit.

use zeroize::{Zeroize, Zeroizing};

const LIMIT: usize = 512;

pub struct Secret(Zeroizing<String>);

impl Default for Secret {
    fn default() -> Self {
        // Asking for all the room up front leaves no copies behind when it grows.
        Self(Zeroizing::new(String::with_capacity(LIMIT)))
    }
}

impl Secret {
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            if self.0.len() + c.len_utf8() <= LIMIT {
                self.0.push(c);
            }
        }
    }

    pub fn backspace(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        self.0.zeroize();
        if self.0.capacity() < LIMIT {
            *self = Self::default();
        }
    }

    pub fn letters(&self) -> usize {
        self.0.chars().count()
    }

    /// Takes it away and leaves this one empty.
    pub fn take(&mut self) -> Zeroizing<String> {
        std::mem::take(self).0
    }
}

#[cfg(test)]
mod tests {
    use super::{Secret, LIMIT};

    #[test]
    fn typing_and_deleting() {
        let mut c = Secret::default();
        c.type_text("año\r\u{8}");
        assert_eq!(c.letters(), 3);
        c.backspace();
        c.backspace();
        c.type_text("b");
        assert_eq!(*c.take(), "ab");
        assert_eq!(c.letters(), 0);
        let place = c.0.capacity();
        c.type_text(&"ñ".repeat(2000));
        assert!(c.letters() == LIMIT / 2 && c.0.capacity() == place);
        c.clear();
        assert_eq!(c.letters(), 0);
    }
}
