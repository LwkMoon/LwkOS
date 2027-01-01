//! Which pieces of a file are there, and who gets the next one. A connection that is
//! done takes over half of the largest piece that somebody else still works on.

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub from: u64,
    /// The first byte that is not part of it any more.
    pub to: u64,
    /// The next byte that is missing.
    pub at: u64,
    pub taken: bool,
}

impl Part {
    pub fn left(&self) -> u64 {
        self.to - self.at
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts(Vec<Part>);

impl Parts {
    pub fn whole(size: u64) -> Self {
        Self(vec![Part { from: 0, to: size, at: 0, taken: false }])
    }

    pub fn size(&self) -> u64 {
        self.0.last().map_or(0, |p| p.to)
    }

    pub fn got(&self) -> u64 {
        self.0.iter().map(|p| p.at - p.from).sum()
    }

    pub fn done(&self) -> bool {
        self.0.iter().all(|p| p.left() == 0)
    }

    /// The next piece to work on. `least`: smaller ones are not worth another connection.
    pub fn take(&mut self, least: u64) -> Option<Part> {
        if let Some(p) = self.0.iter_mut().find(|p| !p.taken && p.left() > 0) {
            p.taken = true;
            return Some(p.clone());
        }
        let (i, most) = self.0.iter().enumerate().filter(|(_, p)| p.left() >= least * 2).max_by_key(|(_, p)| p.left())?;
        let half = most.at + most.left() / 2;
        let new = Part { from: half, to: most.to, at: half, taken: true };
        self.0[i].to = half;
        self.0.insert(i + 1, new.clone());
        Some(new)
    }

    /// The piece that begins there. Its end may have come closer meanwhile.
    fn of(&mut self, from: u64) -> Option<&mut Part> {
        let i = self.0.binary_search_by_key(&from, |p| p.from).ok()?;
        self.0.get_mut(i)
    }

    /// How much of that many bytes still belongs to it.
    pub fn room(&mut self, from: u64, n: u64) -> u64 {
        self.of(from).map_or(0, |p| p.left().min(n))
    }

    pub fn wrote(&mut self, from: u64, n: u64) {
        if let Some(p) = self.of(from) {
            p.at = (p.at + n).min(p.to);
        }
    }

    /// The connection is gone. Whether its piece is complete.
    pub fn leave(&mut self, from: u64) -> bool {
        let Some(p) = self.of(from) else { return true };
        p.taken = false;
        p.left() == 0
    }

    /// Finished neighbours become one, so that the list stays short.
    pub fn tidy(&mut self) {
        let mut out: Vec<Part> = Vec::with_capacity(self.0.len());
        for p in self.0.drain(..) {
            match out.last_mut() {
                // Whoever works on the next one knows it by where it begins.
                Some(last) if last.left() == 0 && !last.taken && !p.taken => {
                    (last.to, last.at) = (p.to, if p.at == p.from { last.to } else { p.at })
                }
                _ => out.push(p),
            }
        }
        self.0 = out;
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|p| format!("{}-{}:{}", p.from, p.to, p.at)).collect::<Vec<_>>().join(" ")
    }

    /// None if that makes no sense, for example after a full disk.
    pub fn read(text: &str) -> Option<Self> {
        let mut all = Vec::new();
        let mut next = 0;
        for one in text.split_whitespace() {
            let (span, at) = one.split_once(':')?;
            let (from, to) = span.split_once('-')?;
            let p = Part { from: from.parse().ok()?, to: to.parse().ok()?, at: at.parse().ok()?, taken: false };
            if p.from != next || p.at < p.from || p.to < p.at {
                return None;
            }
            next = p.to;
            all.push(p);
        }
        (!all.is_empty()).then_some(Self(all))
    }

    /// For the picture of it: how full each of `n` fields is, from 0 to 9.
    pub fn fields(&self, n: u64) -> String {
        let size = self.size();
        if size == 0 || size == u64::MAX {
            return String::new();
        }
        let edge = |i: u64| (u128::from(size) * u128::from(i) / u128::from(n)) as u64;
        let full = |i: u64| {
            let (a, b) = (edge(i), edge(i + 1).max(edge(i) + 1));
            let there: u64 = self.0.iter().map(|p| p.at.min(b).saturating_sub(p.from.max(a))).sum();
            char::from(b'0' + (there * 9 / (b - a)).min(9) as u8)
        };
        (0..n).map(full).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_done_takes_half_of_the_rest() {
        let mut all = Parts::whole(1000);
        let a = all.take(10).unwrap();
        assert_eq!((a.from, a.to), (0, 1000));
        all.wrote(0, 200);
        let b = all.take(10).unwrap();
        assert_eq!((b.from, b.to), (600, 1000));
        // The first one stops where the second began.
        assert_eq!(all.room(0, 9999), 400);
        all.wrote(0, 400);
        assert!(all.leave(0) && !all.done());
        all.wrote(600, 100);
        assert!(!all.leave(600));
        assert_eq!(all.got(), 700);
        // What was left behind is the first thing to do.
        assert_eq!(all.take(10).unwrap().from, 600);
        all.wrote(600, 300);
        assert!(all.leave(600) && all.done() && all.got() == 1000);
        assert!(all.take(10).is_none());
    }

    #[test]
    fn small_rests_are_left_alone() {
        let mut all = Parts::whole(100);
        all.take(60).unwrap();
        assert!(all.take(60).is_none() && all.take(50).is_some());
    }

    #[test]
    fn nothing_is_missing_and_nothing_comes_twice() {
        // Thirty-two connections that are all differently fast.
        let size = 10_000_019;
        let mut there = vec![0u8; size as usize];
        let (mut all, mut hands) = (Parts::whole(size), Vec::<(u64, u64)>::new());
        let mut round = 0u64;
        while !all.done() {
            round += 1;
            while hands.len() < 32 {
                let Some(p) = all.take(4096) else { break };
                hands.push((p.from, p.at));
            }
            hands.retain_mut(|(from, at)| {
                let n = all.room(*from, 1 + (*from * 31 + round * 977) % 40_000);
                (*at..*at + n).for_each(|i| there[i as usize] += 1);
                all.wrote(*from, n);
                *at += n;
                // Sometimes one breaks down.
                let over = all.room(*from, 1) == 0 || (*from + round) % 97 == 0;
                if over {
                    all.leave(*from);
                }
                !over
            });
            if round % 50 == 0 {
                all.tidy();
                assert_eq!(Parts::read(&all.text()).unwrap().got(), all.got());
            }
        }
        assert!(there.iter().all(|n| *n == 1));
    }

    #[test]
    fn is_written_down_and_read_again() {
        let mut all = Parts::whole(1000);
        all.take(1);
        all.wrote(0, 300);
        all.take(1);
        all.leave(0);
        let again = Parts::read(&all.text()).unwrap();
        assert_eq!((again.got(), again.size()), (300, 1000));
        for bad in ["", "0-10", "5-10:5", "0-10:11", "0-10:3 12-20:12", "0-10:x"] {
            assert!(Parts::read(bad).is_none(), "{bad}");
        }
        assert_eq!(again.fields(10), "9990000000");
    }

    #[test]
    fn finished_neighbours_become_one() {
        let mut all = Parts::read("0-10:10 10-20:20 20-30:25 30-40:30").unwrap();
        all.tidy();
        assert_eq!(all.text(), "0-30:25 30-40:30");
        assert_eq!(all.got(), 25);
        let mut all = Parts::read("0-10:10 10-20:10").unwrap();
        all.tidy();
        assert_eq!((all.text().as_str(), all.got()), ("0-20:10", 10));
    }
}
