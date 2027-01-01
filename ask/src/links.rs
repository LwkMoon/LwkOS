//! What a shortcut of Windows points to, and the picture in a program for Windows.
//! Both are files from somewhere, so nothing in here trusts a number that stands in them.

fn word(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}

fn long(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// `C:\Program Files\7-Zip\7zFM.exe`, from a file that ends in .lnk.
pub fn target(link: &[u8]) -> Option<String> {
    if long(link, 0)? != 0x4c {
        return None;
    }
    let (has, mut at) = (long(link, 0x14)?, 0x4c);
    if has & 1 != 0 {
        at += 2 + word(link, at)?;
    }
    // The part that says where the file was.
    if has & 2 == 0 || long(link, at + 8)? & 1 == 0 {
        return None;
    }
    let from = link.get(at.checked_add(long(link, at + 16)?)?..)?;
    let end = from.iter().position(|c| *c == 0)?;
    (end > 0).then(|| from[..end].iter().map(|c| *c as char).collect())
}

struct Program<'a> {
    all: &'a [u8],
    /// Where a section is in memory, how long it is, and where in the file.
    sections: Vec<(usize, usize, usize)>,
    /// Where the pictures and texts begin in the file.
    parts: usize,
}

impl Program<'_> {
    fn read(all: &[u8]) -> Option<Program<'_>> {
        let pe = long(all, 0x3c)?;
        if all.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let (count, more, opt) = (word(all, pe + 6)?, word(all, pe + 20)?, pe + 24);
        let list = opt + if word(all, opt)? == 0x20b { 112 } else { 96 };
        let sections = (0..count.min(96))
            .map_while(|i| {
                let s = opt + more + i * 40;
                Some((long(all, s + 12)?, long(all, s + 8)?.max(long(all, s + 16)?), long(all, s + 20)?))
            })
            .collect();
        let mut program = Program { all, sections, parts: 0 };
        program.parts = program.place(long(all, list + 16)?)?;
        Some(program)
    }

    fn place(&self, memory: usize) -> Option<usize> {
        let (from, _, file) = self.sections.iter().find(|s| memory >= s.0 && memory - s.0 < s.1)?;
        file.checked_add(memory - from)
    }

    /// One step down in the tree of parts: the one with this number, or else the first.
    fn step(&self, folder: usize, id: Option<usize>) -> Option<usize> {
        let at = self.parts.checked_add(folder)?;
        let count = word(self.all, at + 12)? + word(self.all, at + 14)?;
        (0..count.min(4096)).find_map(|i| {
            let e = at + 16 + i * 8;
            let (name, to) = (long(self.all, e)?, long(self.all, e + 4)?);
            id.is_none_or(|id| id == name).then_some(to)
        })
    }

    fn part(&self, kind: usize, id: Option<usize>) -> Option<&[u8]> {
        const FOLDER: usize = 0x8000_0000;
        let mut at = self.step(0, Some(kind))?;
        at = self.step(at.checked_sub(FOLDER)?, id)?;
        // The languages.
        if at >= FOLDER {
            at = self.step(at - FOLDER, None)?;
        }
        let e = self.parts.checked_add(at)?;
        let from = self.place(long(self.all, e)?)?;
        self.all.get(from..from.checked_add(long(self.all, e + 4)?)?)
    }
}

/// The largest picture of a program: a PNG, or a file as Windows calls it .ico.
pub fn picture(program: &[u8]) -> Option<Vec<u8>> {
    const ICON: usize = 3;
    const GROUP: usize = 14;
    let p = Program::read(program)?;
    let group = p.part(GROUP, None)?;
    let sizes = (0..word(group, 4)?).filter_map(|i| group.get(6 + i * 14..20 + i * 14));
    // 0 stands for 256.
    let best = sizes.max_by_key(|e| ((e[0] as usize + 255) % 256, word(e, 6)))?;
    let data = p.part(ICON, Some(word(best, 12)?))?;
    if data.starts_with(b"\x89PNG") {
        return Some(data.to_vec());
    }
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend(&best[..8]);
    ico.extend((data.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(data);
    Some(ico)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(path: &str) -> Vec<u8> {
        let mut l = vec![0; 0x4c];
        l[0] = 0x4c;
        l[0x14] = 3;
        l.extend([4, 0, 1, 2, 3, 4]);
        let mut info = vec![0; 28];
        (info[8], info[16]) = (1, 28);
        info.extend(path.bytes());
        info.push(0);
        info[0] = info.len() as u8;
        l.extend(info);
        l
    }

    #[test]
    fn where_a_shortcut_goes() {
        let l = link(r"C:\Program Files\7-Zip\7zFM.exe");
        assert_eq!(target(&l).as_deref(), Some(r"C:\Program Files\7-Zip\7zFM.exe"));
        for cut in 0..l.len() {
            assert_eq!(target(&l[..cut]), None, "{cut}");
        }
        assert_eq!(target(&[0xff; 300]), None);
    }

    /// A program with nothing but two pictures in it.
    fn program() -> Vec<u8> {
        let mut p = vec![0u8; 0x400];
        let mut put = |at: usize, b: &[u8]| p[at..at + b.len()].copy_from_slice(b);
        let d = |n: u32| n.to_le_bytes();
        put(0x3c, &d(0x40));
        put(0x40, b"PE\0\0");
        put(0x46, &[1, 0]);
        put(0x54, &[0xf0, 0]);
        put(0x58, &[0x0b, 2]);
        put(0x58 + 112 + 16, &d(0x1000));
        let s = 0x58 + 0xf0;
        put(s + 8, &d(0x200));
        put(s + 12, &d(0x1000));
        put(s + 16, &d(0x200));
        put(s + 20, &d(0x200));
        let mut dir = |at: u32, entries: &[(u32, u32)]| {
            put(0x200 + at as usize + 14, &[entries.len() as u8, 0]);
            for (i, (id, to)) in entries.iter().enumerate() {
                put(0x200 + at as usize + 16 + i * 8, &[d(*id), d(*to)].concat());
            }
        };
        let f = 0x8000_0000;
        dir(0, &[(3, f + 0x20), (14, f + 0x40)]);
        dir(0x20, &[(1, 0x60), (2, 0x70)]);
        dir(0x40, &[(9, 0x80)]);
        put(0x260, &[d(0x1100), d(4)].concat());
        put(0x270, &[d(0x1110), d(8)].concat());
        put(0x280, &[d(0x1120), d(34)].concat());
        put(0x300, b"tiny");
        put(0x310, b"\x89PNGbig!");
        put(0x320, &[0, 0, 1, 0, 2, 0, 16, 16, 0, 0, 1, 0, 32, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0, 8, 0, 0, 0, 2, 0]);
        p
    }

    #[test]
    fn the_largest_picture() {
        let p = program();
        assert_eq!(picture(&p).as_deref(), Some(&b"\x89PNGbig!"[..]));
        // Without the large one it is a small one, in a file of its own.
        let mut small = p.clone();
        small[0x324] = 1;
        let ico = picture(&small).unwrap();
        assert_eq!((&ico[..6], &ico[22..]), (&[0, 0, 1, 0, 1, 0][..], &b"tiny"[..]));
        // Nonsense in any place is only no picture.
        for i in 0..p.len() {
            for bad in [0xff, 0x80, 0] {
                let mut broken = p.clone();
                broken[i] = bad;
                picture(&broken);
            }
            picture(&p[..i]);
        }
    }
}
