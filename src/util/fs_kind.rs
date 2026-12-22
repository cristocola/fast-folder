//! What kind of filesystem a folder is on — as much as a move needs: how many
//! requests to keep in flight there, whether a folder rename is one step, and
//! whether a removed folder can come back.
//!
//! fastf still only ever sees a folder. This reads what the operating system
//! says about the mount that folder is on (`/proc/self/mountinfo` on Linux,
//! the volume's drive type and file system name on Windows) — never the
//! network or the cloud behind it.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsKind {
    /// A local disk.
    Local,
    Nfs,
    /// SMB/CIFS, or a Windows network drive.
    Smb,
    /// sshfs: one SFTP request per call, and a rename is one request.
    Sshfs,
    /// rclone: an object store behind a cache that uploads in the background.
    /// A folder rename is a copy and a delete per object, and a removed
    /// folder can be put back by an upload still in flight.
    Rclone,
    /// Another FUSE mount, whose semantics fastf cannot know.
    OtherFuse,
    Unknown,
}

impl FsKind {
    /// Whether every call there is a request to somewhere else.
    pub fn is_remote(self) -> bool {
        !matches!(self, FsKind::Local)
    }
}

/// A volume format whose limits on names and sizes fastf knows by heart: the
/// formats of the sticks and cards people carry a project on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// FAT12, FAT16 and FAT32 alike: no file holds 4 GiB or more.
    Fat,
    /// exFAT: no size limit a project meets.
    ExFat,
}

impl Format {
    /// The most bytes one file may hold there, where the format has a limit:
    /// 4 GiB minus one byte on FAT.
    pub fn max_file_bytes(self) -> Option<u64> {
        match self {
            Format::Fat => Some(u64::from(u32::MAX)),
            Format::ExFat => None,
        }
    }
}

/// The format `path` is on, when it is one of [`Format`]'s. Asked of the
/// folder a copy is written into, and never remembered: a stick can be
/// replaced by another at the same place.
pub fn format_of(path: &Path) -> Option<Format> {
    // A decision, like `fs:as-rclone`: the suites reach the rules of a stick
    // on a disk that would take every name.
    if crate::util::faults::is_armed("fs:as-fat") {
        return Some(Format::Fat);
    }
    if crate::util::faults::is_armed("fs:as-exfat") {
        return Some(Format::ExFat);
    }
    imp::format_of(path)
}

/// The format a mount's type name stands for (`vfat`, `exfat`, …).
pub fn format_from_type_name(name: &str) -> Option<Format> {
    match name {
        "vfat" | "msdos" | "umsdos" => Some(Format::Fat),
        "exfat" => Some(Format::ExFat),
        _ => None,
    }
}

/// The kind of filesystem `path` is on. Memoised by mount: bases are few, and
/// a move asks about them several times.
pub fn of(path: &Path) -> FsKind {
    // A decision, like `move:force-staged`: the suites take the rclone paths
    // on a local disk.
    if crate::util::faults::is_armed("fs:as-rclone") {
        return FsKind::Rclone;
    }
    static MEMO: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, FsKind>>> =
        std::sync::Mutex::new(None);
    if let Ok(memo) = MEMO.lock()
        && let Some(kind) = memo.as_ref().and_then(|memo| memo.get(path))
    {
        return *kind;
    }
    let kind = imp::of(path);
    if let Ok(mut memo) = MEMO.lock() {
        memo.get_or_insert_with(Default::default)
            .insert(path.to_path_buf(), kind);
    }
    kind
}

/// [`of`], asked again rather than remembered: whether a mount is still
/// there. An unmounted FUSE mount point is an ordinary empty folder, so the
/// kind is how "the old copy is gone" is told from "its mount is not there".
pub fn of_now(path: &Path) -> FsKind {
    if crate::util::faults::is_armed("fs:as-rclone") {
        return FsKind::Rclone;
    }
    imp::of(path)
}

/// Which mount `path` is on now — its mount point and type, as one line the
/// records index keeps — where the system can say (Linux). An unmounted
/// mount point is an ordinary empty folder on the mount above it, and
/// everything under it reads as gone; comparing this with what it was tells
/// "gone" from "not mounted". `None` where the system cannot say.
pub fn mount_identity(path: &Path) -> Option<String> {
    // Counted: a move reads the mount table a few times, never once per
    // entry (`a_staged_move_walks_each_tree_as_few_times_as_it_can`).
    crate::util::trace::hit("mount table");
    imp::mount_identity(path)
}

/// The kind a mount's type name stands for (`fuse.rclone`, `nfs4`, …).
pub fn from_type_name(name: &str) -> FsKind {
    match name {
        "fuse.rclone" => FsKind::Rclone,
        "fuse.sshfs" => FsKind::Sshfs,
        "nfs" | "nfs4" => FsKind::Nfs,
        "cifs" | "smb3" | "smbfs" => FsKind::Smb,
        name if name.starts_with("fuse") => FsKind::OtherFuse,
        _ => FsKind::Local,
    }
}

/// One line of `mountinfo`: a folder of a filesystem (`root`, as that
/// filesystem spells it), the device it is on, where it is mounted, and the
/// filesystem's type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountLine {
    /// `major:minor`: one filesystem, however many places show it.
    pub dev: String,
    /// The folder of that filesystem this mount shows: `/` for the whole of
    /// it, `/@home/user/Projects/X/data` for a bind or a subvolume.
    pub root: PathBuf,
    pub point: PathBuf,
    pub fstype: String,
}

/// Every line of `mountinfo`'s text, in its order: a later line is a later
/// mount, which hides an earlier one at the same point.
pub fn mount_lines(mountinfo: &str) -> Vec<MountLine> {
    mountinfo
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let dash = fields.iter().position(|field| *field == "-")?;
            Some(MountLine {
                dev: fields.get(2)?.to_string(),
                root: PathBuf::from(unescape(fields.get(3)?)),
                point: PathBuf::from(unescape(fields.get(4)?)),
                fstype: fields.get(dash + 1)?.to_string(),
            })
        })
        .collect()
}

/// The mount in `table` that holds `path`, and the rest of `path` below its
/// point: the longest point that contains it, the later mount where two
/// points are the same, since the later one hides the earlier.
pub fn covering<'a>(table: &'a [MountLine], path: &Path) -> Option<(&'a MountLine, PathBuf)> {
    let mut best: Option<&MountLine> = None;
    for line in table {
        if path.starts_with(&line.point)
            && best.is_none_or(|longest| {
                line.point.as_os_str().len() >= longest.point.as_os_str().len()
            })
        {
            best = Some(line);
        }
    }
    let line = best?;
    let rest = path.strip_prefix(&line.point).ok()?.to_path_buf();
    Some((line, rest))
}

/// Where `in_fs`, a folder of filesystem `dev` as that filesystem spells it,
/// can be reached through the mount table `host`: every mount of `dev` whose
/// root holds it, joined onto that mount's point. A subvolume mounted twice
/// has two spellings; a folder no mount here shows has none.
pub fn host_paths(host: &[MountLine], dev: &str, in_fs: &Path) -> Vec<PathBuf> {
    host.iter()
        .filter(|line| line.dev == dev)
        .filter_map(|line| {
            let rest = in_fs.strip_prefix(&line.root).ok()?;
            Some(if rest.as_os_str().is_empty() {
                line.point.clone()
            } else {
                line.point.join(rest)
            })
        })
        .collect()
}

/// The mount `path` is on, from `mountinfo`'s text: its point and its type.
pub fn mount_of(mountinfo: &str, path: &Path) -> Option<(PathBuf, String)> {
    let table = mount_lines(mountinfo);
    covering(&table, path).map(|(line, _)| (line.point.clone(), line.fstype.clone()))
}

/// The mount points strictly inside `path`, where the system can say without
/// a walk (Linux: `/proc/self/mountinfo`); `None` where it cannot, and the
/// caller has to walk the tree to find out.
pub fn mounts_inside(path: &Path) -> Option<Vec<PathBuf>> {
    imp::mounts_inside(path)
}

/// The mount points in `mountinfo`'s text that are strictly inside `path`.
pub fn mount_points_inside(mountinfo: &str, path: &Path) -> Vec<PathBuf> {
    mountinfo
        .lines()
        .filter_map(|line| line.split_whitespace().nth(4))
        .map(|point| PathBuf::from(unescape(point)))
        .filter(|point| point != path && point.starts_with(path))
        .collect()
}

/// The mount point of a drive that belongs above `path` and is not there, or
/// `None`. `/etc/fstab` says where a drive belongs; its folder stays behind,
/// empty, on the disk above, and a write into it lands on that disk and is
/// hidden once the drive is mounted. Only Linux answers: a drive that is not
/// there fails every call on Windows. A mount nothing in `fstab` names (by
/// hand, by a desktop, an rclone or sshfs service) cannot be seen.
///
/// Read from the two tables and compared as written: a look at the mount
/// itself can hang on one that stopped answering. `path` should be absolute
/// with its links resolved (`util::paths::drive_away` does that).
pub fn away(path: &Path) -> Option<PathBuf> {
    // A decision, like `fs:as-rclone`: a folder holding the marker stands for
    // the mount point of a drive that is not there, on any OS.
    if crate::util::faults::is_armed("fs:drive-away") {
        return path
            .ancestors()
            .find(|folder| folder.join(AWAY_MARKER).exists())
            .map(Path::to_path_buf);
    }
    imp::away(path)
}

/// The file that marks a folder as a drive's empty mount point while
/// `fs:drive-away` is armed.
pub const AWAY_MARKER: &str = ".fastf-test-away";

/// The mount point of `path`'s filesystem when the block device under it no
/// longer exists: a stick that was pulled stays in the mount table for a
/// while, mounted by `fstab`, by a desktop or by hand. Only Linux answers.
///
/// For the words about a failure: it reads the mount table and `/sys`, never
/// the mount. `path` should be absolute with its links resolved.
pub fn device_gone(path: &Path) -> Option<PathBuf> {
    // A decision, like `fs:drive-away`: a folder holding the marker stands for
    // the mount point of a stick that was pulled.
    if crate::util::faults::is_armed("fs:device-gone") {
        return path
            .ancestors()
            .find(|folder| folder.join(GONE_MARKER).exists())
            .map(Path::to_path_buf);
    }
    imp::device_gone(path)
}

/// The file that marks a folder as a pulled stick's mount point while
/// `fs:device-gone` is armed.
pub const GONE_MARKER: &str = ".fastf-test-gone";

/// [`device_gone`] over `mountinfo`'s text; `exists` says whether the block
/// device `major:minor` is still there. Major 0 is no block device (a network
/// or FUSE mount, btrfs, tmpfs).
pub fn device_gone_in(
    mountinfo: &str,
    path: &Path,
    exists: impl Fn(&str) -> bool,
) -> Option<PathBuf> {
    let table = mount_lines(mountinfo);
    let (line, _) = covering(&table, path)?;
    let block = !line.dev.starts_with("0:");
    (block && !exists(&line.dev)).then(|| line.point.clone())
}

/// Filesystem types in `fstab` that no drive stands behind.
const PSEUDO_TYPES: &[&str] = &[
    "swap",
    "proc",
    "sysfs",
    "devpts",
    "devtmpfs",
    "debugfs",
    "tracefs",
    "securityfs",
    "configfs",
    "efivarfs",
    "cgroup",
    "cgroup2",
    "pstore",
    "bpf",
    "mqueue",
    "hugetlbfs",
    "fusectl",
    "binfmt_misc",
];

/// The mount points `fstab`'s text declares: not `/`, not swap or a
/// filesystem of the kernel's own.
pub fn fstab_points(fstab: &str) -> Vec<PathBuf> {
    fstab
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let spec = fields.next()?;
            let point = fields.next()?;
            let kind = fields.next().unwrap_or("");
            if spec.starts_with('#') || PSEUDO_TYPES.contains(&kind) {
                return None;
            }
            let point: PathBuf = Path::new(&unescape(point)).components().collect();
            // `has_root`, since Windows calls no `/mnt/x` absolute and the tests of
            // this text run there too.
            (point.has_root() && point != Path::new("/")).then_some(point)
        })
        .collect()
}

/// [`away`] over the two tables' text. `real` spells an unmounted point of
/// `fstab` as `mountinfo` would (a link above it resolved). The longest point
/// holding `path` decides; it is there when `path` is on a mount at that point
/// or below it, an `autofs` one included, since that mounts on first use.
pub fn away_in(
    fstab: &str,
    mountinfo: &str,
    path: &Path,
    real: impl Fn(&Path) -> PathBuf,
) -> Option<PathBuf> {
    let mounted: Vec<PathBuf> = mount_lines(mountinfo)
        .into_iter()
        .map(|line| line.point)
        .collect();
    let (written, point, inside) = fstab_points(fstab)
        .into_iter()
        .filter_map(|written| {
            let point = if mounted.contains(&written) {
                written.clone()
            } else {
                real(&written)
            };
            let rest = path
                .strip_prefix(&written)
                .or_else(|_| path.strip_prefix(&point))
                .ok()?;
            let inside = point.join(rest);
            Some((written, point, inside))
        })
        .max_by_key(|(_, point, _)| point.components().count())?;
    let there = mounted
        .iter()
        .any(|mount| mount.starts_with(&point) && inside.starts_with(mount));
    (!there).then_some(written)
}

/// `mountinfo` writes a space, a tab, a newline and a backslash in a mount
/// point as three octal digits (`\040`).
fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let digits: String = chars.clone().take(3).collect();
            if digits.len() == 3
                && let Ok(code) = u8::from_str_radix(&digits, 8)
            {
                out.push(char::from(code));
                for _ in 0..3 {
                    chars.next();
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{Format, FsKind};
    use std::path::{Path, PathBuf};

    pub(super) fn mounts_inside(path: &Path) -> Option<Vec<PathBuf>> {
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        Some(super::mount_points_inside(&mountinfo, path))
    }

    pub(super) fn mount_identity(path: &Path) -> Option<String> {
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        let (point, kind) = super::mount_of(&mountinfo, path)?;
        Some(format!(
            "{kind} {}",
            crate::util::paths::display_path(&point)
        ))
    }

    pub(super) fn away(path: &Path) -> Option<PathBuf> {
        // A table that cannot be read says nothing is away.
        let fstab = std::fs::read_to_string("/etc/fstab").ok()?;
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        super::away_in(&fstab, &mountinfo, path, |point| {
            // The folder above is resolved, never the point itself: `mount`
            // follows a link on the way and `mountinfo` says where it led.
            match (point.parent(), point.file_name()) {
                (Some(parent), Some(name)) => crate::util::paths::canonical(parent)
                    .map(|parent| parent.join(name))
                    .unwrap_or_else(|_| point.to_path_buf()),
                _ => point.to_path_buf(),
            }
        })
    }

    pub(super) fn device_gone(path: &Path) -> Option<PathBuf> {
        let devices = Path::new("/sys/dev/block");
        // Without `/sys` every device would read as gone.
        if !devices.is_dir() {
            return None;
        }
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        super::device_gone_in(&mountinfo, path, |dev| {
            !matches!(devices.join(dev).try_exists(), Ok(false))
        })
    }

    pub(super) fn of(path: &Path) -> FsKind {
        let Ok(mountinfo) = std::fs::read_to_string("/proc/self/mountinfo") else {
            return FsKind::Unknown;
        };
        match super::mount_of(&mountinfo, path) {
            Some((_, kind)) => super::from_type_name(&kind),
            None => FsKind::Unknown,
        }
    }

    pub(super) fn format_of(path: &Path) -> Option<Format> {
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        let (_, kind) = super::mount_of(&mountinfo, path)?;
        super::format_from_type_name(&kind)
    }
}

#[cfg(windows)]
mod imp {
    use super::{Format, FsKind};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    /// A mount inside a folder on Windows is a reparse point in it, which only
    /// a walk finds.
    pub(super) fn mounts_inside(_path: &Path) -> Option<Vec<PathBuf>> {
        None
    }

    /// A drive that is not there fails every call on Windows; nothing reads
    /// as gone.
    pub(super) fn mount_identity(_path: &Path) -> Option<String> {
        None
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetVolumePathNameW(path: *const u16, volume: *mut u16, length: u32) -> i32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_length: u32,
            serial: *mut u32,
            component_length: *mut u32,
            flags: *mut u32,
            file_system: *mut u16,
            file_system_length: u32,
        ) -> i32;
    }

    /// A pulled drive takes its letter with it on Windows.
    pub(super) fn device_gone(_path: &Path) -> Option<PathBuf> {
        None
    }

    /// A drive that is not there leaves no folder behind on Windows.
    pub(super) fn away(_path: &Path) -> Option<PathBuf> {
        None
    }

    const DRIVE_REMOTE: u32 = 4;

    /// The kind of filesystem `path` is on, from the name its volume gives
    /// itself. **Asked of the volume the mount manager names, else of the
    /// drive's own root**: a drive it does not know — every WinFsp mount,
    /// which is how rclone mounts on Windows — gets the path itself back from
    /// `GetVolumePathNameW` (with 1005), and a path that is no root has no
    /// volume information, so asked alone it reads as a local disk. An rclone
    /// drive's root `S:\` answers `FUSE-rclone`.
    pub(super) fn of(path: &Path) -> FsKind {
        [volume_root(path), drive_root(path)]
            .into_iter()
            .flatten()
            .find_map(|root| {
                let name = file_system_name(&root)?;
                // SAFETY: a NUL-terminated root.
                let remote = unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE;
                Some(classify(&name, remote))
            })
            .unwrap_or(FsKind::Unknown)
    }

    /// The format of the volume `path` is on, from the name it gives its file
    /// system (`FAT32`, `exFAT`), asked the way [`of`] asks.
    pub(super) fn format_of(path: &Path) -> Option<Format> {
        [volume_root(path), drive_root(path)]
            .into_iter()
            .flatten()
            .find_map(|root| file_system_name(&root))
            .and_then(|name| format_named(&name))
    }

    /// The format a volume's own name for its file system stands for.
    pub(super) fn format_named(name: &str) -> Option<Format> {
        match name.to_ascii_lowercase().as_str() {
            "fat" | "fat32" => Some(Format::Fat),
            "exfat" => Some(Format::ExFat),
            _ => None,
        }
    }

    /// WinFsp's FUSE layer names itself (`FUSE-rclone`, `FUSE-sshfs`).
    pub(super) fn classify(name: &str, remote: bool) -> FsKind {
        let name = name.to_ascii_lowercase();
        if name.contains("rclone") {
            FsKind::Rclone
        } else if name.contains("sshfs") {
            FsKind::Sshfs
        } else if name.starts_with("fuse") {
            FsKind::OtherFuse
        } else if remote {
            FsKind::Smb
        } else {
            FsKind::Local
        }
    }

    /// The mount manager's answer, NUL-terminated.
    fn volume_root(path: &Path) -> Option<Vec<u16>> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut root = vec![0u16; 1024];
        // SAFETY: NUL-terminated input and an output buffer of the length the
        // call is told.
        let got =
            unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
        (got != 0).then_some(root)
    }

    /// `S:\` for anything on drive S, `\\server\share\` for anything on a
    /// share, NUL-terminated; the verbatim forms alike.
    fn drive_root(path: &Path) -> Option<Vec<u16>> {
        use std::path::{Component, Prefix};
        let Component::Prefix(prefix) = path.components().next()? else {
            return None;
        };
        let root = match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                format!("{}:\\", letter as char)
            }
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                "\\\\{}\\{}\\",
                server.to_string_lossy(),
                share.to_string_lossy()
            ),
            _ => return None,
        };
        Some(root.encode_utf16().chain([0]).collect())
    }

    /// The name the volume at `root` gives its file system.
    fn file_system_name(root: &[u16]) -> Option<String> {
        let mut file_system = vec![0u16; 64];
        // SAFETY: a NUL-terminated root and an output buffer of the length
        // the call is told.
        let named = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                file_system.as_mut_ptr(),
                file_system.len() as u32,
            )
        } != 0;
        let end = file_system.iter().position(|c| *c == 0).unwrap_or(0);
        named.then(|| String::from_utf16_lossy(&file_system[..end]))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    use super::{Format, FsKind};
    use std::path::{Path, PathBuf};

    pub(super) fn format_of(_path: &Path) -> Option<Format> {
        None
    }

    pub(super) fn of(_path: &Path) -> FsKind {
        FsKind::Unknown
    }

    pub(super) fn away(_path: &Path) -> Option<PathBuf> {
        None
    }

    pub(super) fn device_gone(_path: &Path) -> Option<PathBuf> {
        None
    }

    pub(super) fn mounts_inside(_path: &Path) -> Option<Vec<PathBuf>> {
        None
    }

    pub(super) fn mount_identity(_path: &Path) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTINFO: &str = "\
42 1 0:34 /@ / rw,noatime shared:1 - btrfs /dev/mapper/root rw
28 42 0:82 / /mnt/cloud rw,nosuid shared:641 - fuse.rclone remote:bucket/projects rw
540 42 0:124 / /mnt/other\\040machine rw,nosuid shared:264 - fuse.sshfs host:/p rw
541 42 0:125 / /mnt/share rw shared:265 - cifs //nas/share rw
";

    #[test]
    fn the_longest_mount_that_holds_the_path_decides() {
        let kind = |path: &str| {
            mount_of(MOUNTINFO, Path::new(path)).map(|(_, kind)| from_type_name(&kind))
        };
        assert_eq!(kind("/mnt/cloud/lab"), Some(FsKind::Rclone));
        assert_eq!(kind("/mnt/other machine/x"), Some(FsKind::Sshfs));
        assert_eq!(kind("/mnt/share"), Some(FsKind::Smb));
        assert_eq!(kind("/home/user/Projects"), Some(FsKind::Local));
        // A sibling whose name only starts the same is not inside the mount.
        assert_eq!(kind("/mnt/cloudy"), Some(FsKind::Local));
    }

    /// A stick's format is read from its mount's type; anything else, and a
    /// FUSE mount whose real format is behind it, has none.
    #[test]
    fn a_mounts_type_names_the_format_of_a_stick() {
        let mountinfo = "22 1 0:21 / / rw - btrfs /dev/x rw\n\
             40 22 8:17 / /run/media/me/STICK rw - vfat /dev/sdb1 rw\n\
             41 22 8:33 / /run/media/me/CARD rw - exfat /dev/sdc1 rw\n\
             42 22 8:49 / /run/media/me/DRIVE rw - fuseblk /dev/sdd1 rw\n";
        let format = |path: &str| {
            mount_of(mountinfo, Path::new(path)).and_then(|(_, kind)| format_from_type_name(&kind))
        };
        assert_eq!(format("/run/media/me/STICK/base"), Some(Format::Fat));
        assert_eq!(format("/run/media/me/CARD"), Some(Format::ExFat));
        assert_eq!(format("/run/media/me/DRIVE"), None);
        assert_eq!(format("/home/me"), None);
        assert_eq!(format_from_type_name("msdos"), Some(Format::Fat));
        assert_eq!(
            Format::Fat.max_file_bytes(),
            Some(4 * 1024 * 1024 * 1024 - 1)
        );
        assert_eq!(Format::ExFat.max_file_bytes(), None);
    }

    /// The decision points answer for any folder.
    #[cfg(debug_assertions)]
    #[test]
    fn the_decision_points_make_any_folder_a_stick() {
        let here = Path::new("/");
        crate::util::faults::with_thread_fault("fs:as-fat", || {
            assert_eq!(format_of(here), Some(Format::Fat));
        });
        crate::util::faults::with_thread_fault("fs:as-exfat", || {
            assert_eq!(format_of(here), Some(Format::ExFat));
        });
    }

    const FSTAB: &str = "\
# /etc/fstab: a comment, then a blank line

UUID=1111\t/\tbtrfs\tsubvol=@ 0 0
UUID=2222 none swap defaults 0 0
tmpfs /proc proc defaults 0 0
UUID=3333 /mnt/backup/ exfat noauto 0 2
LABEL=A /mnt/a ext4 defaults 0 2
LABEL=B /mnt/a/b ext4 defaults 0 2
UUID=4444 /mnt/my\\040disk vfat defaults 0 0
/srv/data /mnt/bound none bind 0 0
//nas/share /mnt/nas cifs x-systemd.automount 0 0
/swapfile swap swap defaults 0 0
";

    fn away_at(mounted: &[&str], path: &str) -> Option<PathBuf> {
        let mountinfo: String = std::iter::once("/")
            .chain(mounted.iter().copied())
            .enumerate()
            .map(|(at, point)| {
                let point = point.replace(' ', "\\040");
                format!("{at} 1 8:{at} / {point} rw - ext4 /dev/x rw\n")
            })
            .collect();
        away_in(FSTAB, &mountinfo, Path::new(path), Path::to_path_buf)
    }

    #[test]
    fn a_drive_fstab_names_and_nothing_is_mounted_at_is_away() {
        let gone = |point: &str| Some(PathBuf::from(point));
        assert_eq!(away_at(&[], "/mnt/backup"), gone("/mnt/backup"));
        assert_eq!(away_at(&[], "/mnt/backup/Projects/x"), gone("/mnt/backup"));
        assert_eq!(away_at(&["/mnt/backup"], "/mnt/backup/Projects"), None);
        // A sibling whose name only starts the same, and a folder no line
        // names, are on the disk above and are what they look like.
        assert_eq!(away_at(&[], "/mnt/backups"), None);
        assert_eq!(away_at(&[], "/home/user/Projects"), None);
        assert_eq!(away_at(&[], "/proc/x"), None);
        assert_eq!(away_at(&[], "/mnt/my disk/x"), gone("/mnt/my disk"));
        assert_eq!(away_at(&["/mnt/my disk"], "/mnt/my disk/x"), None);
        assert_eq!(away_at(&[], "/mnt/bound"), gone("/mnt/bound"));
        // systemd mounts it on first use.
        assert_eq!(away_at(&["/mnt/nas"], "/mnt/nas/x"), None);
    }

    #[test]
    fn a_mount_inside_a_mount_is_asked_by_the_longest_line() {
        let gone = |point: &str| Some(PathBuf::from(point));
        assert_eq!(away_at(&["/mnt/a"], "/mnt/a/b/x"), gone("/mnt/a/b"));
        assert_eq!(away_at(&["/mnt/a"], "/mnt/a/c"), None);
        assert_eq!(away_at(&[], "/mnt/a/c"), gone("/mnt/a"));
        assert_eq!(away_at(&["/mnt/a", "/mnt/a/b"], "/mnt/a/b/x"), None);
        // Something mounted by hand under a point that has no drive holds
        // the path itself.
        assert_eq!(away_at(&["/mnt/a/usb"], "/mnt/a/usb/x"), None);
    }

    #[test]
    fn a_mount_whose_block_device_is_no_longer_there_is_gone() {
        let mountinfo = "22 1 0:21 / / rw - btrfs /dev/x rw\n\
             40 22 8:17 / /run/media/me/STICK rw - exfat /dev/sdb1 rw\n\
             41 22 0:50 / /mnt/nas rw - cifs //nas/share rw\n";
        let gone = |path: &str| device_gone_in(mountinfo, Path::new(path), |_| false);
        assert_eq!(
            gone("/run/media/me/STICK/Projects/x"),
            Some(PathBuf::from("/run/media/me/STICK"))
        );
        // No block device under it: nothing to be gone.
        assert_eq!(gone("/mnt/nas/x"), None);
        assert_eq!(gone("/home/me"), None);
        assert_eq!(
            device_gone_in(mountinfo, Path::new("/run/media/me/STICK"), |dev| dev
                == "8:17"),
            None
        );
    }

    /// `/mnt` is a link on some systems: `mountinfo` names where it leads.
    #[test]
    fn a_point_written_through_a_link_is_found_where_it_leads() {
        let real = |point: &Path| match point.strip_prefix("/mnt") {
            Ok(rest) => Path::new("/var/mnt").join(rest),
            Err(_) => point.to_path_buf(),
        };
        let mounted = "1 0 8:1 / /var/mnt/backup rw - ext4 /dev/x rw\n";
        let fstab = "UUID=1 /mnt/backup ext4 defaults 0 0\n";
        for path in ["/mnt/backup/x", "/var/mnt/backup/x"] {
            assert_eq!(away_in(fstab, mounted, Path::new(path), real), None);
            assert_eq!(
                away_in(fstab, "", Path::new(path), real),
                Some(PathBuf::from("/mnt/backup"))
            );
        }
    }

    /// Two mounts at one point: the later hides the earlier.
    #[test]
    fn the_later_of_two_mounts_at_one_point_decides() {
        let mountinfo = "22 1 0:21 / / rw - btrfs /dev/x rw\n\
             40 22 0:40 / /mnt/a rw - ext4 /dev/y rw\n\
             41 22 0:41 / /mnt/a rw - fuse.rclone r2: rw\n";
        assert_eq!(
            mount_of(mountinfo, Path::new("/mnt/a/x")),
            Some((PathBuf::from("/mnt/a"), "fuse.rclone".to_string()))
        );
    }

    /// A container's bind of a project folder, as its own table says it,
    /// found again in the host's: the same device, the host's root a prefix
    /// of the bound folder. A path the container reports is translated
    /// through its own table first.
    #[test]
    fn a_bound_folder_is_found_in_the_host_table() {
        let host = mount_lines(
            "22 1 0:42 /@ / rw - btrfs /dev/x rw\n\
             23 22 0:42 /@home /home rw - btrfs /dev/x rw\n\
             24 22 0:50 / /mnt/cloud rw - fuse.rclone r: rw\n",
        );
        let container = mount_lines(
            "900 800 0:60 / / rw - overlay overlay rw\n\
             901 900 0:42 /@home/u/Projects/X/v2/addon/data /app/data rw - btrfs /dev/x rw\n",
        );
        let bind = &container[1];
        assert_eq!(
            bind.root,
            PathBuf::from("/@home/u/Projects/X/v2/addon/data")
        );
        assert_eq!(
            host_paths(&host, &bind.dev, &bind.root),
            vec![PathBuf::from("/home/u/Projects/X/v2/addon/data")]
        );
        let (line, rest) = covering(&container, Path::new("/app/data/db/x.sqlite")).unwrap();
        assert_eq!(line.point, PathBuf::from("/app/data"));
        assert_eq!(
            host_paths(&host, &line.dev, &line.root.join(rest)),
            vec![PathBuf::from(
                "/home/u/Projects/X/v2/addon/data/db/x.sqlite"
            )]
        );
    }

    #[test]
    fn an_escaped_root_and_two_host_spellings() {
        let host = mount_lines(
            "22 1 0:42 /@home /home rw - btrfs /dev/x rw\n\
             23 1 0:42 /@home /srv/home rw - btrfs /dev/x rw\n",
        );
        let lines = mount_lines("5 1 0:42 /@home/u/My\\040Work /w rw - btrfs /dev/x rw\n");
        assert_eq!(lines[0].root, PathBuf::from("/@home/u/My Work"));
        assert_eq!(
            host_paths(&host, "0:42", &lines[0].root),
            vec![
                PathBuf::from("/home/u/My Work"),
                PathBuf::from("/srv/home/u/My Work")
            ]
        );
        assert!(
            host_paths(&host, "0:99", Path::new("/x")).is_empty(),
            "a filesystem mounted nowhere here has no spelling here"
        );
        assert!(
            host_paths(&host, "0:42", Path::new("/@data/x")).is_empty(),
            "a folder of it no mount here shows has none either"
        );
    }

    #[test]
    fn mount_type_names_map_to_kinds() {
        assert_eq!(from_type_name("fuse.rclone"), FsKind::Rclone);
        assert_eq!(from_type_name("fuse.sshfs"), FsKind::Sshfs);
        assert_eq!(from_type_name("fuse.gocryptfs"), FsKind::OtherFuse);
        assert_eq!(from_type_name("nfs4"), FsKind::Nfs);
        assert_eq!(from_type_name("ext4"), FsKind::Local);
    }

    #[test]
    fn mounts_inside_a_folder_are_read_from_mountinfo() {
        let mountinfo = "22 1 0:21 / / rw - btrfs /dev/x rw\n\
             40 22 0:40 / /home/user/proj/data rw - fuse.sshfs host: rw\n\
             41 22 0:41 / /home/user/project rw - fuse.rclone r2: rw\n\
             42 22 0:42 / /home/user/proj rw - tmpfs tmpfs rw\n";
        assert_eq!(
            mount_points_inside(mountinfo, Path::new("/home/user/proj")),
            vec![PathBuf::from("/home/user/proj/data")],
            "a mount at the folder itself, or beside it, is not inside it"
        );
    }

    /// What a volume calls its file system, as the kinds fastf knows.
    #[cfg(windows)]
    #[test]
    fn volume_names_map_to_kinds() {
        assert_eq!(imp::classify("FUSE-rclone", false), FsKind::Rclone);
        assert_eq!(imp::classify("FUSE-rclone", true), FsKind::Rclone);
        assert_eq!(imp::classify("SSHFS", true), FsKind::Sshfs);
        assert_eq!(imp::classify("FUSE-gocryptfs", false), FsKind::OtherFuse);
        assert_eq!(imp::classify("NTFS", true), FsKind::Smb);
        assert_eq!(imp::classify("NTFS", false), FsKind::Local);
    }

    /// A look at a real drive, for the VM: `FASTF_FSKIND_PROBE=S:\p7`.
    #[cfg(windows)]
    #[test]
    #[ignore = "a probe of a real drive, run by hand in the VM's desktop session"]
    fn what_a_drive_is() {
        let Ok(path) = std::env::var("FASTF_FSKIND_PROBE") else {
            return;
        };
        let path = PathBuf::from(path);
        let canonical = crate::util::paths::canonical(&path).unwrap();
        println!("plain {} -> {:?}", path.display(), imp::of(&path));
        println!(
            "canonical {} -> {:?}",
            canonical.display(),
            imp::of(&canonical)
        );
    }
}
