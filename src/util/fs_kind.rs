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
