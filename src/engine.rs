use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::Sender,
};
use std::time::{Duration, Instant, SystemTime};
use walkdir::WalkDir;
use windows_sys::Win32::Foundation::{
    ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, ERROR_USER_MAPPED_FILE,
};
use windows_sys::Win32::Storage::FileSystem::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    All,
    Image,
    Video,
    Audio,
    Document,
}
impl Kind {
    pub const LIST: [(Kind, &'static str); 5] = [
        (Self::All, "全部"),
        (Self::Image, "图片"),
        (Self::Video, "视频"),
        (Self::Audio, "音频"),
        (Self::Document, "文档"),
    ];
    fn matches(self, path: &Path) -> bool {
        let extensions = match self {
            Self::All => return true,
            Self::Image => {
                "jpg jpeg png gif bmp tif tiff webp avif heic heif ico svg dng raw cr2 nef arw jxl"
            }
            Self::Video => "mp4 avi mkv mov wmv m4v webm flv mpg mpeg ts m2ts 3gp rmvb",
            Self::Audio => "mp3 wav flac aac m4a ogg opus ape wma aiff alac",
            Self::Document => {
                "pdf doc docx xls xlsx ppt pptx txt md csv rtf odt ods odp epub wps et dps"
            }
        };
        path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            extensions
                .split_whitespace()
                .any(|v| v.eq_ignore_ascii_case(e))
        })
    }
}
#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    pub recursive: bool,
    pub same_name: bool,
    pub min: u64,
    pub kind: Kind,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            recursive: true,
            same_name: false,
            min: 1,
            kind: Kind::All,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
    pub marked: bool,
    identity: (u32, u32, u32),
}
#[derive(Debug, Clone)]
pub struct Group {
    pub files: Vec<Item>,
    digest: blake3::Hash,
}
#[derive(Clone, Copy)]
pub enum Keep {
    Newest,
    Oldest,
    First,
}
impl Group {
    pub fn select(&mut self, keep: Keep) {
        let idx = match keep {
            Keep::Newest => self
                .files
                .iter()
                .enumerate()
                .max_by_key(|(_, f)| f.modified)
                .map(|(i, _)| i)
                .unwrap_or(0),
            Keep::Oldest => self
                .files
                .iter()
                .enumerate()
                .min_by_key(|(_, f)| f.modified)
                .map(|(i, _)| i)
                .unwrap_or(0),
            Keep::First => 0,
        };
        self.keep(idx);
    }
    pub fn keep(&mut self, idx: usize) {
        if idx < self.files.len() {
            for (i, f) in self.files.iter_mut().enumerate() {
                f.marked = i != idx;
            }
        }
    }
    pub fn toggle(&mut self, idx: usize) -> bool {
        if !self.files[idx].marked && self.files.iter().filter(|f| !f.marked).take(2).count() < 2 {
            return false;
        }
        self.files[idx].marked = !self.files[idx].marked;
        true
    }
    pub fn extra(&self) -> u64 {
        self.files[0].size * (self.files.len() - 1) as u64
    }
}
#[derive(Default, Clone, Debug)]
pub struct Stats {
    pub seen: usize,
    pub checked: usize,
    pub total: usize,
    pub errors: usize,
    pub skipped: usize,
    pub busy: usize,
    pub first_busy: Option<String>,
    pub sidecars: usize,
    pub elapsed: Duration,
    pub bytes: u64,
    pub total_bytes: u64,
    pub first_error: Option<String>,
    pub enumerated: bool,
}
impl Stats {
    // Only sharing and byte-range locks are normal skips. Keep access-denied and I/O errors visible.
    fn skip_busy(&mut self, error: &io::Error, path: &Path) -> bool {
        if !matches!(
            error.raw_os_error().map(|n| n as u32),
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_USER_MAPPED_FILE)
        ) {
            return false;
        }
        self.skipped += 1;
        self.busy += 1;
        self.first_busy
            .get_or_insert_with(|| path.display().to_string());
        true
    }
    fn walk_error(&mut self, e: walkdir::Error) {
        if let (Some(path), Some(error)) = (e.path(), e.io_error())
            && e.depth() > 0
            && self.skip_busy(error, path)
        {
            return;
        }
        self.failed(e.to_string());
    }
    fn failed(&mut self, msg: String) {
        self.errors += 1;
        self.first_error.get_or_insert(msg);
    }
}
pub enum Event {
    Progress(Stats),
    Found(Group),
    End(bool),
    Processed(usize),
    Recycled {
        ok: usize,
        failed: usize,
        first_error: Option<String>,
    },
}
pub type Cancel = Arc<AtomicBool>;
const UNSAFE_FLAGS: u32 =
    FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_OFFLINE;
// SQLite adds these suffixes to the entire database filename, including its extension.
// For extensionless or custom database names, require a matching base file.
fn sqlite_sidecar(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Some((base, suffix)) = name.rsplit_once('-') else {
        return false;
    };
    if base.is_empty()
        || !["shm", "wal", "journal"]
            .iter()
            .any(|s| suffix.eq_ignore_ascii_case(s))
    {
        return false;
    }
    let ext = base
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default();
    ["db", "db3", "sqlite", "sqlite3", "s3db", "sl3"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
        || path.with_file_name(base).is_file()
}
fn blocked(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & UNSAFE_FLAGS != 0
}
fn open(path: &Path, share: u32) -> io::Result<Option<(File, Item)>> {
    let f = File::options()
        .read(true)
        .share_mode(share)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN)
        .open(path)?;
    let meta = f.metadata()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The live File owns the handle throughout this call.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if !meta.is_file() || blocked(&meta) || info.nNumberOfLinks != 1 {
        return Ok(None);
    }
    let item = Item {
        path: path.to_owned(),
        size: meta.len(),
        modified: meta.modified()?,
        marked: false,
        identity: (
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ),
    };
    Ok(Some((f, item)))
}
fn digest(
    f: &mut File,
    buf: &mut [u8],
    stop: &AtomicBool,
    stats: &mut Stats,
    mut report: impl FnMut(&mut Stats),
) -> io::Result<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    loop {
        if stop.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "停止"));
        }
        let n = f.read(buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        stats.bytes += n as u64;
        report(stats);
    }
    Ok(hash.finalize())
}

pub fn scan(roots: Vec<PathBuf>, options: Options, stop: Cancel, tx: Sender<Event>) {
    let start = Instant::now();
    let mut last = start;
    let mut stats = Stats::default();
    let mut report = |s: &mut Stats| {
        if last.elapsed() >= Duration::from_millis(95) {
            s.elapsed = start.elapsed();
            last = Instant::now();
            let _ = tx.send(Event::Progress(s.clone()));
        }
    };
    let mut buckets = BTreeMap::<u64, Vec<PathBuf>>::new();
    let mut visited = HashSet::new();
    'roots: for root in roots {
        if stop.load(Relaxed) {
            break;
        }
        if !root.is_dir() {
            stats.failed(format!("无法访问目录 {}", root.display()));
            continue;
        }
        let mut walker = WalkDir::new(&root)
            .follow_root_links(false)
            .max_depth(if options.recursive { usize::MAX } else { 1 })
            .into_iter();
        while let Some(result) = walker.next() {
            if stop.load(Relaxed) {
                break 'roots;
            }
            report(&mut stats);
            let entry = match result {
                Ok(v) => v,
                Err(e) => {
                    stats.walk_error(e);
                    continue;
                }
            };
            let path = entry.path();
            if entry.file_type().is_file() && options.kind.matches(path) && sqlite_sidecar(path) {
                stats.skipped += 1;
                stats.sidecars += 1;
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    if entry.file_type().is_dir() {
                        walker.skip_current_dir();
                    }
                    stats.walk_error(e);
                    continue;
                }
            };
            // Windows drive roots normally carry the System flag.
            let drive_root = path.has_root() && path.parent().is_none() && meta.is_dir();
            if (blocked(&meta) && !drive_root)
                || entry.path_is_symlink()
                || entry.file_name().eq_ignore_ascii_case("$RECYCLE.BIN")
            {
                if entry.file_type().is_dir() {
                    walker.skip_current_dir();
                }
                if entry.depth() == 0 {
                    stats.failed(format!(
                        "系统目录或链接不可作为扫描位置  {}",
                        path.display()
                    ));
                } else {
                    stats.skipped += 1;
                }
                continue;
            }
            if meta.is_dir() {
                if options.recursive && !visited.insert(path.to_owned()) {
                    walker.skip_current_dir();
                }
                continue;
            }
            if !meta.is_file() || meta.len() < options.min || !options.kind.matches(path) {
                continue;
            }
            stats.seen += 1;
            buckets
                .entry(meta.len())
                .or_default()
                .push(entry.into_path());
        }
    }
    stats.total = buckets.values().filter(|v| v.len() > 1).map(Vec::len).sum();
    stats.total_bytes = buckets
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(size, v)| size.saturating_mul(v.len() as u64))
        .fold(0, u64::saturating_add);
    stats.enumerated = true;
    let mut buf = vec![0u8; 1024 * 1024];
    'sizes: for (size, paths) in buckets.into_iter().rev() {
        if stop.load(Relaxed) {
            break;
        }
        if paths.len() < 2 {
            continue;
        }
        let mut groups = HashMap::new();
        let mut seen = HashSet::new();
        for path in paths {
            if stop.load(Relaxed) {
                break 'sizes;
            }
            report(&mut stats);
            let result = (|| -> io::Result<_> {
                let Some((mut f, item)) = open(&path, FILE_SHARE_READ)? else {
                    return Ok(None);
                };
                if item.size != size {
                    return Err(io::Error::other("文件大小已变化"));
                }
                if !seen.insert(item.identity) {
                    return Ok(None);
                }
                let hash = digest(&mut f, &mut buf, &stop, &mut stats, &mut report)?;
                Ok(Some((item, hash)))
            })();
            if stop.load(Relaxed) {
                break 'sizes;
            }
            stats.checked += 1;
            match result {
                Ok(Some((item, hash))) => {
                    let name = options.same_name.then(|| {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                    });
                    groups
                        .entry((hash, name))
                        .or_insert_with(Vec::new)
                        .push(item);
                }
                Ok(None) => stats.skipped += 1,
                Err(_) if stop.load(Relaxed) => break 'sizes,
                Err(e) if stats.skip_busy(&e, &path) => {}
                Err(e) => stats.failed(format!("{}  {e}", path.display())),
            }
        }
        for ((digest, _), mut files) in groups {
            if stop.load(Relaxed) {
                break 'sizes;
            }
            if files.len() < 2 {
                continue;
            }
            files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
            if tx.send(Event::Found(Group { files, digest })).is_err() {
                return;
            }
        }
    }
    stats.elapsed = start.elapsed();
    let _ = tx.send(Event::Progress(stats));
    let _ = tx.send(Event::End(stop.load(Relaxed)));
}

// Keep the retained copy open without write/delete sharing until the whole group is processed.
fn verify(old: &Item, expected: blake3::Hash, buf: &mut [u8]) -> io::Result<File> {
    let Some((mut file, now)) = open(&old.path, FILE_SHARE_READ)? else {
        return Err(io::Error::other("文件不再是普通文件"));
    };
    if now.identity != old.identity
        || now.size != old.size
        || now.modified != old.modified
        || digest(
            &mut file,
            buf,
            &AtomicBool::new(false),
            &mut Stats::default(),
            |_| {},
        )? != expected
    {
        return Err(io::Error::other("扫描后文件已变化"));
    }
    // Only grant delete sharing to the shell after hashing. Check the path again while
    // the first handle still prevents moves, then retain the second handle for recycling.
    if old.marked {
        let Some((target, check)) = open(&old.path, FILE_SHARE_READ | FILE_SHARE_DELETE)? else {
            return Err(io::Error::other("文件类型已变化"));
        };
        if check.identity != old.identity {
            return Err(io::Error::other("文件路径已变化"));
        }
        return Ok(target);
    }
    Ok(file)
}
pub fn recycle(groups: Vec<Group>, tx: Sender<Event>) {
    let mut last = Instant::now();
    let mut ok = 0;
    let mut failed = 0;
    let mut first_error = None;
    let mut buf = vec![0u8; 1024 * 1024];
    for group in groups {
        let keep = group
            .files
            .iter()
            .filter(|f| !f.marked)
            .find_map(|f| verify(f, group.digest, &mut buf).ok());
        for item in group.files.iter().filter(|f| f.marked) {
            let result = (|| -> io::Result<()> {
                if keep.is_none() {
                    return Err(io::Error::other("没有可验证的保留文件"));
                }
                let _target = verify(item, group.digest, &mut buf)?;
                trash::delete(&item.path).map_err(io::Error::other)
            })();
            match result {
                Ok(_) => ok += 1,
                Err(e) => {
                    failed += 1;
                    first_error.get_or_insert_with(|| format!("{}  {e}", item.path.display()));
                }
            }
            if last.elapsed() >= Duration::from_millis(90) {
                last = Instant::now();
                if tx.send(Event::Processed(ok + failed)).is_err() {
                    return;
                }
            }
        }
    }
    let _ = tx.send(Event::Recycled {
        ok,
        failed,
        first_error,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    fn run(paths: Vec<PathBuf>, opts: Options) -> (Vec<Group>, Stats) {
        let (tx, rx) = channel();
        scan(paths, opts, Cancel::default(), tx);
        let mut groups = Vec::new();
        let mut stats = Stats::default();
        for ev in rx {
            match ev {
                Event::Found(g) => groups.push(g),
                Event::Progress(s) => stats = s,
                Event::End(b) => assert!(!b),
                _ => unreachable!(),
            }
        }
        (groups, stats)
    }
    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        fs::create_dir(p.join("子目录")).unwrap();
        for name in ["a.JPG", "子目录/A.jpg", "第三份.txt"] {
            fs::write(p.join(name), b"1234").unwrap();
        }
        fs::write(p.join("unique.jpg"), b"2345").unwrap();
        fs::write(p.join("empty"), b"").unwrap();
        d
    }
    #[test]
    fn exact_and_filters() {
        let d = fixture();
        let p = d.path();
        let roots = vec![p.to_owned(), p.join("子目录")];
        let (groups, s) = run(roots.clone(), Options::default());
        assert_eq!(
            (
                groups.len(),
                groups[0].files.len(),
                s.seen,
                groups[0].extra()
            ),
            (1, 3, 4, 8)
        );
        for opt in [
            Options {
                same_name: true,
                ..Default::default()
            },
            Options {
                kind: Kind::Image,
                ..Default::default()
            },
            Options {
                recursive: false,
                ..Default::default()
            },
        ] {
            assert_eq!(run(vec![p.to_owned()], opt).0[0].files.len(), 2);
        }
        assert!(
            run(
                roots,
                Options {
                    min: 5,
                    ..Default::default()
                }
            )
            .0
            .is_empty()
        );
    }
    #[test]
    fn independent_roots_and_marked_view() {
        let d = fixture();
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("foreign.dat"), b"1234").unwrap();
        fs::write(other.path().join("other.jpg"), b"2345").unwrap();
        let (groups, s) = run(
            vec![d.path().into(), other.path().into()],
            Options::default(),
        );
        assert_eq!((s.seen, s.checked, s.total_bytes, s.bytes), (6, 6, 24, 24));
        let mut results = crate::Results::default();
        for mut g in groups {
            g.select(Keep::First);
            results.push(g);
        }
        results.refresh();
        assert_eq!(
            (
                results.rows.len(),
                results.marked,
                results.marked_size,
                results.extra
            ),
            (8, 4, 16, 16)
        );
        results.only_marked = true;
        results.refresh();
        assert_eq!(results.rows.len(), 6);
        for &crate::Row(g, i) in &results.rows {
            if let Some(i) = i {
                assert!(results.groups[g].files[i].marked);
            }
        }
    }
    #[test]
    fn skip_locked_database_files_before_hashing() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        for name in [
            "digikam4.db-shm",
            "recognition.db-shm",
            "similarity.db-shm",
            "thumbnails-digikam.db-shm",
            ".differ_cache.db-wal",
            "library.SQLITE3-JOURNAL",
            "mycache-wal",
            "mycache",
        ] {
            fs::write(p.join(name), b"data").unwrap();
        }
        let _locked = File::options()
            .read(true)
            .share_mode(0)
            .open(p.join("digikam4.db-shm"))
            .unwrap();
        let (groups, s) = run(vec![p.into()], Options::default());
        assert!(groups.is_empty());
        assert_eq!(
            (s.errors, s.skipped, s.sidecars, s.busy, s.seen, s.bytes),
            (0, 7, 7, 0, 1, 0)
        );
        assert!(!sqlite_sidecar(&p.join("daily-journal")));
        assert!(!sqlite_sidecar(&p.join("mycache-wal.txt")));
    }
    #[test]
    fn locked_candidate_is_skipped_then_scanned_after_release() {
        let d = fixture();
        let p = d.path();
        let locked = p.join("a.JPG");
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap();
        let (groups, s) = run(vec![p.into()], Options::default());
        assert_eq!(
            (s.errors, s.busy, s.skipped, groups[0].files.len()),
            (0, 1, 1, 2)
        );
        assert_eq!(s.first_busy.as_deref(), locked.to_str());
        assert!(s.first_error.is_none());
        drop(lock);
        let (groups, s) = run(vec![p.into()], Options::default());
        assert_eq!(
            (s.errors, s.busy, s.skipped, groups[0].files.len()),
            (0, 0, 0, 3)
        );
    }
    #[test]
    fn access_errors_are_not_treated_as_locks() {
        let mut s = Stats::default();
        let p = Path::new("sample");
        for code in [5, 2, 23] {
            assert!(!s.skip_busy(&io::Error::from_raw_os_error(code), p));
        }
        for code in [32, 33, 1224] {
            assert!(s.skip_busy(&io::Error::from_raw_os_error(code), p));
        }
        assert_eq!((s.skipped, s.busy), (3, 3));
    }
    #[test]
    fn hardlinks_are_skipped() {
        let d = fixture();
        let p = d.path();
        fs::hard_link(p.join("a.JPG"), p.join("alias")).unwrap();
        let (groups, s) = run(vec![p.into()], Options::default());
        assert_eq!((groups[0].files.len(), s.skipped), (2, 2));
    }
    #[test]
    fn require_keeper() {
        let d = fixture();
        let mut g = run(vec![d.path().into()], Options::default()).0.remove(0);
        for mode in [Keep::First, Keep::Oldest, Keep::Newest] {
            g.select(mode);
            let i = g.files.iter().position(|f| !f.marked).unwrap();
            assert!(!g.toggle(i));
            assert_eq!(g.files.iter().filter(|f| f.marked).count(), 2);
        }
    }
    #[test]
    fn cancel_and_missing() {
        let (tx, rx) = channel();
        scan(
            vec![],
            Options::default(),
            Arc::new(AtomicBool::new(true)),
            tx,
        );
        assert!(matches!(rx.iter().last(), Some(Event::End(true))));
        let d = fixture();
        assert_eq!(
            run(vec![d.path().join("missing")], Options::default())
                .1
                .errors,
            1
        );
    }
    fn clean(g: Group) -> (usize, usize, Option<String>) {
        let (tx, rx) = channel();
        recycle(vec![g], tx);
        match rx.into_iter().last().unwrap() {
            Event::Recycled {
                ok,
                failed,
                first_error,
            } => (ok, failed, first_error),
            _ => unreachable!(),
        }
    }
    #[test]
    fn refuse_stale_or_invalid_plan() {
        let d = fixture();
        let mut g = run(vec![d.path().into()], Options::default()).0.remove(0);
        for f in &mut g.files {
            f.marked = true;
        }
        assert_eq!(clean(g.clone()).1, 3);
        g.keep(0);
        fs::write(&g.files[0].path, b"5678").unwrap();
        assert_eq!(clean(g.clone()).1, 2);
        g.keep(1);
        fs::write(&g.files[2].path, b"5678").unwrap();
        assert_eq!(clean(g.clone()).1, 2);
        assert!(g.files.iter().all(|f| f.path.exists()));
    }
    #[test]
    #[ignore = "Moves only a generated test file to the Windows Recycle Bin, then restores it"]
    fn recycle_roundtrip() {
        let d = fixture();
        let mut g = run(vec![d.path().into()], Options::default()).0.remove(0);
        let path = g.files[1].path.clone();
        let keeper = g.files[0].path.clone();
        g.toggle(1);
        assert_eq!(clean(g), (1, 0, None));
        assert!(!path.exists() && keeper.exists());
        let entry = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .find(|i| i.original_parent.join(&i.name) == path)
            .unwrap();
        trash::os_limited::restore_all([entry]).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"1234");
    }
}
