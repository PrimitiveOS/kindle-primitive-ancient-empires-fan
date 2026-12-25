//! The game files in one archive, read where they lie.
//!
//! A package with a thousand small files installs slowly on the Kindle: the Store journals and
//! moves each file on its own. The games therefore ship their art (`www/`) and exported data
//! (`data/`) as one file, `game.tar`, and read each picture or map from it by position. Nothing
//! is unpacked on the device.
//!
//! The file is a plain uncompressed tar (ustar), so `tar tf game.tar` lists it. Its first member,
//! [`INDEX`], lists every other member's data offset, size and name, so opening it reads two
//! blocks instead of a header per file. An archive without that index is read by walking its
//! headers. The writer sorts the names and sets every date and owner to zero, so the same files
//! always give the same bytes.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

/// The name of the first member, which lists the others.
pub const INDEX: &str = "PACK-INDEX";

const BLOCK: u64 = 512;

/// An open archive: its file and where each member's data is.
pub struct Pack {
    file: File,
    path: PathBuf,
    members: HashMap<String, (u64, u64)>,
}

fn invalid(path: &Path, why: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()))
}

fn padded(size: u64) -> u64 {
    size.div_ceil(BLOCK) * BLOCK
}

fn field(header: &[u8], at: usize, len: usize) -> &[u8] {
    let raw = &header[at..at + len];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(len);
    &raw[..end]
}

fn octal(header: &[u8], at: usize, len: usize) -> Option<u64> {
    let text = std::str::from_utf8(field(header, at, len)).ok()?.trim_matches(|c| c == ' ' || c == '\0');
    if text.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(text, 8).ok()
}

fn checksum(header: &[u8; BLOCK as usize]) -> u64 {
    header.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { u64::from(b' ') } else { u64::from(b) }).sum()
}

/// A member's header: its name, size and whether it holds a regular file. `None` at the end.
fn parse_header(path: &Path, header: &[u8; BLOCK as usize]) -> io::Result<Option<(String, u64, bool)>> {
    if header.iter().all(|&b| b == 0) {
        return Ok(None);
    }
    if octal(header, 148, 8) != Some(checksum(header)) {
        return Err(invalid(path, "a member header is damaged"));
    }
    let name = String::from_utf8(field(header, 0, 100).to_vec()).map_err(|_| invalid(path, "a member name is not UTF-8"))?;
    let prefix = if &header[257..262] == b"ustar" { field(header, 345, 155) } else { &[] };
    let name = if prefix.is_empty() {
        name
    } else {
        let prefix = std::str::from_utf8(prefix).map_err(|_| invalid(path, "a member name is not UTF-8"))?;
        format!("{prefix}/{name}")
    };
    let size = octal(header, 124, 12).ok_or_else(|| invalid(path, "a member size is not a number"))?;
    let regular = matches!(header[156], b'0' | 0);
    Ok(Some((name, size, regular)))
}

impl Pack {
    pub fn open(path: &Path) -> io::Result<Pack> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut pack = Pack { file, path: path.to_path_buf(), members: HashMap::new() };
        let mut header = [0u8; BLOCK as usize];
        pack.file.read_exact_at(&mut header, 0).map_err(|e| invalid(path, format!("not an archive ({e})")))?;
        match parse_header(path, &header)? {
            Some((name, size, true)) if name == INDEX => pack.read_index(size, length)?,
            _ => pack.walk(length)?,
        }
        Ok(pack)
    }

    fn add(&mut self, name: String, offset: u64, size: u64, length: u64) -> io::Result<()> {
        if name.is_empty() || offset.checked_add(size).is_none_or(|end| end > length) {
            return Err(invalid(&self.path, format!("member {name:?} lies outside the file")));
        }
        if self.members.insert(name.clone(), (offset, size)).is_some() {
            return Err(invalid(&self.path, format!("member {name:?} appears twice")));
        }
        Ok(())
    }

    fn read_index(&mut self, size: u64, length: u64) -> io::Result<()> {
        if BLOCK + size > length {
            return Err(invalid(&self.path, "the index lies outside the file"));
        }
        let mut text = vec![0u8; size as usize];
        self.file.read_exact_at(&mut text, BLOCK)?;
        let text = String::from_utf8(text).map_err(|_| invalid(&self.path, "the index is not UTF-8"))?;
        for line in text.lines() {
            let mut parts = line.splitn(3, ' ');
            let (Some(offset), Some(size), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
                return Err(invalid(&self.path, format!("index line {line:?}")));
            };
            let number = |t: &str| u64::from_str_radix(t, 16).map_err(|_| invalid(&self.path, format!("index line {line:?}")));
            let (offset, size) = (number(offset)?, number(size)?);
            self.add(name.to_string(), offset, size, length)?;
        }
        Ok(())
    }

    fn walk(&mut self, length: u64) -> io::Result<()> {
        let mut at = 0;
        let mut header = [0u8; BLOCK as usize];
        while at + BLOCK <= length {
            self.file.read_exact_at(&mut header, at)?;
            let Some((name, size, regular)) = parse_header(&self.path, &header)? else { break };
            if regular && name != INDEX {
                self.add(name, at + BLOCK, size, length)?;
            }
            at += BLOCK + padded(size);
        }
        Ok(())
    }

    /// The bytes of a member, by its name in the archive (`www/i/unit/grave.png`).
    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let &(offset, size) = self
            .members
            .get(name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{}: no {name}", self.path.display())))?;
        let mut bytes = vec![0u8; size as usize];
        self.file.read_exact_at(&mut bytes, offset)?;
        Ok(bytes)
    }

    pub fn read_to_string(&self, name: &str) -> io::Result<String> {
        String::from_utf8(self.read(name)?).map_err(|_| invalid(&self.path, format!("{name} is not UTF-8")))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.members.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Every regular file under `dir`, as `/`-separated names relative to it. Links are followed.
fn files_under(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let meta = fs::metadata(&path)?;
        if meta.is_dir() {
            files_under(&path, base, out)?;
        } else if meta.is_file() {
            let relative = path.strip_prefix(base).map_err(io::Error::other)?;
            let parts: Option<Vec<&str>> = relative.components().map(|c| c.as_os_str().to_str()).collect();
            let name = parts.ok_or_else(|| invalid(&path, "the name is not UTF-8"))?.join("/");
            out.push((name, path));
        }
    }
    Ok(())
}

/// The ustar name and prefix fields for `name`.
fn split_name(name: &str) -> io::Result<(&str, &str)> {
    if name.len() <= 100 {
        return Ok(("", name));
    }
    name.char_indices()
        .filter(|&(i, c)| c == '/' && i <= 155 && name.len() - i - 1 <= 100 && i > 0)
        .map(|(i, _)| (&name[..i], &name[i + 1..]))
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("{name}: the name is too long for the archive")))
}

fn header(name: &str, size: u64) -> io::Result<[u8; BLOCK as usize]> {
    let (prefix, short) = split_name(name)?;
    let mut h = [0u8; BLOCK as usize];
    h[..short.len()].copy_from_slice(short.as_bytes());
    let mut put = |at: usize, text: &str| h[at..at + text.len()].copy_from_slice(text.as_bytes());
    put(100, "0000644");
    put(108, "0000000");
    put(116, "0000000");
    put(124, &format!("{size:011o}"));
    put(136, "00000000000");
    put(156, "0");
    put(257, "ustar");
    put(263, "00");
    put(345, prefix);
    let sum = checksum(&h);
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    Ok(h)
}

/// Writes the files under each `(name, dir)` into one archive at `out`, as `name/<path>`.
/// Returns the number of files. The archive is written beside `out` and moved into place.
pub fn write(out: &Path, roots: &[(&str, &Path)]) -> io::Result<usize> {
    let mut files = Vec::new();
    for (name, dir) in roots {
        let mut found = Vec::new();
        files_under(dir, dir, &mut found)?;
        files.extend(found.into_iter().map(|(rel, path)| (format!("{name}/{rel}"), path)));
    }
    files.sort();
    if files.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the same name appears twice"));
    }
    let sizes: Vec<u64> = files.iter().map(|(_, path)| fs::metadata(path).map(|m| m.len())).collect::<io::Result<_>>()?;
    // Fixed-width numbers, so the index's own length is known before the offsets are.
    let index_len: u64 = files.iter().map(|(name, _)| 16 + 1 + 16 + 1 + name.len() as u64 + 1).sum();
    let mut index = String::with_capacity(index_len as usize);
    let mut at = BLOCK + padded(index_len);
    for ((name, _), size) in files.iter().zip(&sizes) {
        index.push_str(&format!("{:016x} {size:016x} {name}\n", at + BLOCK));
        at += BLOCK + padded(*size);
    }
    debug_assert_eq!(index.len() as u64, index_len);

    let tmp = out.with_extension("tar.tmp");
    let mut w = io::BufWriter::new(File::create(&tmp)?);
    let zeros = [0u8; BLOCK as usize];
    let member = |w: &mut io::BufWriter<File>, name: &str, bytes: &[u8]| -> io::Result<()> {
        w.write_all(&header(name, bytes.len() as u64)?)?;
        w.write_all(bytes)?;
        w.write_all(&zeros[..(padded(bytes.len() as u64) - bytes.len() as u64) as usize])
    };
    member(&mut w, INDEX, index.as_bytes())?;
    for ((name, path), size) in files.iter().zip(&sizes) {
        let bytes = fs::read(path)?;
        if bytes.len() as u64 != *size {
            return Err(invalid(path, "the file changed while it was packed"));
        }
        member(&mut w, name, &bytes)?;
    }
    w.write_all(&zeros)?;
    w.write_all(&zeros)?;
    w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    fs::rename(&tmp, out)?;
    Ok(files.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ae-pack-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample(dir: &Path) -> PathBuf {
        let www = dir.join("src-www");
        fs::create_dir_all(www.join("i/unit")).unwrap();
        fs::write(www.join("i/unit/grave.png"), b"grave").unwrap();
        fs::write(www.join("empty.txt"), b"").unwrap();
        fs::write(www.join("block.bin"), vec![7u8; 512]).unwrap();
        let deep = format!("{}/{}", "d".repeat(90), "e".repeat(60));
        fs::create_dir_all(www.join(&deep)).unwrap();
        fs::write(www.join(&deep).join("long-name.json"), b"{\"a\":1}").unwrap();
        www
    }

    #[test]
    fn files_come_back_by_name_through_the_index() {
        let dir = scratch("index");
        let www = sample(&dir);
        let out = dir.join("game.tar");
        assert_eq!(write(&out, &[("www", &www)]).unwrap(), 4);
        let pack = Pack::open(&out).unwrap();
        assert_eq!(pack.len(), 4);
        assert_eq!(pack.read("www/i/unit/grave.png").unwrap(), b"grave");
        assert_eq!(pack.read("www/empty.txt").unwrap(), b"");
        assert_eq!(pack.read("www/block.bin").unwrap(), vec![7u8; 512]);
        let deep = format!("www/{}/{}/long-name.json", "d".repeat(90), "e".repeat(60));
        assert_eq!(pack.read_to_string(&deep).unwrap(), "{\"a\":1}");
        assert!(!pack.contains(INDEX));
        assert_eq!(pack.read("www/missing.png").unwrap_err().kind(), io::ErrorKind::NotFound);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_same_files_give_the_same_bytes() {
        let dir = scratch("same");
        let www = sample(&dir);
        write(&dir.join("a.tar"), &[("www", &www)]).unwrap();
        write(&dir.join("b.tar"), &[("www", &www)]).unwrap();
        assert_eq!(fs::read(dir.join("a.tar")).unwrap(), fs::read(dir.join("b.tar")).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_archive_without_the_index_is_read_by_its_headers() {
        let dir = scratch("walk");
        let www = sample(&dir);
        let out = dir.join("game.tar");
        write(&out, &[("www", &www)]).unwrap();
        // Rename the index member, as an archive from another tool would lack it.
        let mut bytes = fs::read(&out).unwrap();
        bytes[0] = b'X';
        let mut h: [u8; 512] = bytes[..512].try_into().unwrap();
        let sum = checksum(&h);
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        bytes[..512].copy_from_slice(&h);
        fs::write(&out, &bytes).unwrap();
        let pack = Pack::open(&out).unwrap();
        assert_eq!(pack.len(), 5, "the renamed index is an ordinary member now");
        assert_eq!(pack.read("www/i/unit/grave.png").unwrap(), b"grave");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_or_cut_archive_is_refused() {
        let dir = scratch("damaged");
        let www = sample(&dir);
        let out = dir.join("game.tar");
        write(&out, &[("www", &www)]).unwrap();
        let good = fs::read(&out).unwrap();
        let mut bad = good.clone();
        bad[10] ^= 1;
        fs::write(&out, &bad).unwrap();
        assert!(Pack::open(&out).is_err(), "a changed header byte fails its checksum");
        fs::write(&out, &good[..2048]).unwrap();
        assert!(Pack::open(&out).is_err(), "members past the end of a cut file are refused");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_system_tar_lists_the_same_members() {
        let dir = scratch("tar");
        let www = sample(&dir);
        let out = dir.join("game.tar");
        write(&out, &[("www", &www)]).unwrap();
        let Ok(listing) = std::process::Command::new("tar").arg("-tf").arg(&out).output() else { return };
        let mut names: Vec<String> = String::from_utf8(listing.stdout).unwrap().lines().map(str::to_string).collect();
        names.sort();
        let mut expected: Vec<String> = Pack::open(&out).unwrap().members.keys().cloned().collect();
        expected.push(INDEX.into());
        expected.sort();
        assert_eq!(names, expected);
        fs::remove_dir_all(&dir).unwrap();
    }
}
