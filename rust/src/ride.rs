/// One camera transition per mount. An explicit perspective change wins.
#[derive(Default)]
pub struct Ride<T> {
    mounted: bool,
    restore: Option<T>,
}

impl<T: Copy + Eq> Ride<T> {
    pub fn update(&mut self, riding: bool, current: T, rear: T) -> Option<T> {
        if self.mounted && current != rear {
            self.restore = None;
        }
        if riding == self.mounted {
            return None;
        }
        self.mounted = riding;
        if !riding {
            return self.restore.take();
        }
        if current == rear {
            return None;
        }
        self.restore = Some(current);
        Some(rear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mount_once_and_restore() {
        for original in [0, 1, 2] {
            let mut r = Ride::default();
            assert_eq!(r.update(true, original, 1), (original != 1).then_some(1));
            assert_eq!(r.update(true, 1, 1), None);
            assert_eq!(r.update(false, 1, 1), (original != 1).then_some(original));
            assert_eq!(r.update(false, original, 1), None);
        }
    }
    #[test]
    fn manual_cycle_cancels_restore() {
        let mut r = Ride::default();
        assert_eq!(r.update(true, 0, 1), Some(1));
        assert_eq!(r.update(true, 2, 1), None);
        assert_eq!(r.update(true, 1, 1), None);
        assert_eq!(r.update(false, 1, 1), None);
    }
}
