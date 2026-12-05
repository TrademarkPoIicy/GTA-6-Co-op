//! A player's story, handed to those who join: the game's saves as the
//! layer keeps them on disk (every save container's newest version: the
//! story's progress, the money, the weapons, the character), packed into
//! one piece that the host's session serves and a joining player fetches.
//!
//! On the joining player's PC nothing is ever deleted. Their own saves are
//! copied to a backup and then moved aside, whole, before the host's story
//! is put where the game looks for saves; they are moved back when the
//! player asks for their own story again. Both moves are done only while
//! the game is closed (the caller's part), so that a running game never
//! saves one story over the other. The settings container is neither sent
//! nor moved: each player keeps their own settings.
//!
//! Where things are, for a title whose saves are at `<title>/saves/<user>/
//! <service>` (the "provider" folder, holding one folder per container,
//! each with versions `v<N>/`):
//!
//! - `<title>/6m/ready.6ms`, `ready.txt`: a story fetched and not yet put
//!   in place, and whose it is;
//! - `<title>/6m/in-place.txt`: whose story is in place now, if one is;
//! - `<title>/6m/own/`: the player's own containers while it is;
//! - `<title>/6m/backups/<when>/`: a copy of the provider folder from before
//!   each change (the newest ten are kept);
//! - `<title>/6m/stories/<whose>-<when>/`: what a story left behind when the
//!   player went back to their own (or on to another).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A story's bytes travel in parts of this size.
pub const PART: usize = 1024;
/// No story is larger than this.
pub const MAX_STORY: usize = 48 << 20;
const MAGIC: &[u8; 4] = b"6MS1";
const MAX_CONTAINERS: usize = 256;
const MAX_FILES: usize = 512;
const BACKUPS_KEPT: usize = 10;

/// A story packed into one piece, and the name it goes by (the first bytes
/// of its hash): two stories with the same id are the same.
#[derive(Clone, PartialEq, Eq)]
pub struct Story {
    pub id: [u8; 16],
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for Story {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Story({}, {} bytes)", hex(&self.id), self.bytes.len())
    }
}

/// One save container of a story: its folder's name, its version, its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub folder: String,
    pub version: u64,
    pub files: Vec<(String, Vec<u8>)>,
}

/// `bytes` as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The 16 bytes `text` names in hex.
pub fn unhex(text: &str) -> Option<[u8; 16]> {
    let text = text.trim();
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Whether `name` can be a container's folder: the layer's own names (the
/// container's name with every byte but letters, digits, `-` and `_`
/// written as `%XX`, then `~` and a hash), and nothing that could name
/// another place.
fn folder_ok(name: &str) -> bool {
    (1..=120).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'%' | b'~'))
}

/// Whether `name` can be a file of a container's version: a blob (its
/// number) or the manifest.
fn file_ok(name: &str) -> bool {
    name == "manifest" || ((1..=6).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_digit()))
}

/// The settings container: each player's own, never part of a story.
fn is_settings(folder: &str) -> bool {
    folder.to_ascii_lowercase().starts_with("settings")
}

/// The number of a committed version's folder (`v12`), if it is one.
fn version_of(name: &str) -> Option<u64> {
    let digits = name.strip_prefix('v')?;
    (!digits.is_empty() && digits.len() <= 18 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// The newest committed version in a container's folder: (number, folder).
fn newest_version(container: &Path) -> Option<(u64, PathBuf)> {
    fs::read_dir(container)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((version_of(e.file_name().to_str()?)?, e.path())))
        .max_by_key(|(n, _)| *n)
}

/// The containers in a provider folder: (folder name, path), by name.
fn containers_in(provider: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(provider)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path())))
        .filter(|(name, path)| folder_ok(name) && newest_version(path).is_some())
        .collect();
    found.sort();
    found
}

/// What a provider folder holds, as a number that changes when a save is
/// made: for noticing that the story should be packed again.
pub fn signature(provider: &Path) -> u64 {
    let mut hasher = blake3::Hasher::new();
    for (name, path) in containers_in(provider) {
        if is_settings(&name) {
            continue;
        }
        if let Some((version, _)) = newest_version(&path) {
            hasher.update(name.as_bytes());
            hasher.update(&version.to_le_bytes());
        }
    }
    u64::from_le_bytes(hasher.finalize().as_bytes()[..8].try_into().expect("8 bytes"))
}

/// The provider folder among a title's saves (`<saves>/<user>/<service>`):
/// the one saved to last, if there are several.
pub fn provider_in(saves: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for user in fs::read_dir(saves).ok()?.flatten().filter(|e| e.path().is_dir()) {
        for service in fs::read_dir(user.path()).into_iter().flatten().flatten() {
            let path = service.path();
            if !path.is_dir() {
                continue;
            }
            let newest = containers_in(&path)
                .iter()
                .filter_map(|(_, c)| newest_version(c))
                .filter_map(|(_, v)| fs::metadata(v).and_then(|m| m.modified()).ok())
                .max();
            if let Some(when) = newest
                && best.as_ref().is_none_or(|(had, _)| when > *had)
            {
                best = Some((when, path));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// The provider folder of the game whose layer keeps its data under
/// `data` (`<data>/<title>/saves/...`): the one saved to last.
pub fn provider_under(data: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for title in fs::read_dir(data).ok()?.flatten() {
        let Some(provider) = provider_in(&title.path().join("saves")) else {
            continue;
        };
        let when = fs::metadata(&provider)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(had, _)| when > *had) {
            best = Some((when, provider));
        }
    }
    best.map(|(_, path)| path)
}

/// The title's folder a provider folder is in (`<title>/saves/<user>/
/// <service>`), where this keeps its own things under `6m/`.
fn title_of(provider: &Path) -> io::Result<PathBuf> {
    provider
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|title| title.join("6m"))
        .ok_or_else(|| io::Error::other("not a saves folder"))
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_owned())
}

impl Story {
    /// The story of `bytes`.
    pub fn from_bytes(bytes: Vec<u8>) -> Story {
        let hash = blake3::hash(&bytes);
        Story {
            id: hash.as_bytes()[..16].try_into().expect("16 bytes"),
            bytes,
        }
    }

    /// Packs the story a provider folder holds: every container's newest
    /// version but the settings'. `None` if there is no save there.
    pub fn pack(provider: &Path) -> io::Result<Option<Story>> {
        let mut containers = Vec::new();
        for (folder, path) in containers_in(provider) {
            if is_settings(&folder) {
                continue;
            }
            let Some((version, dir)) = newest_version(&path) else {
                continue;
            };
            let mut files = Vec::new();
            for entry in fs::read_dir(&dir)?.flatten() {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if file_ok(&name) && entry.path().is_file() {
                    files.push((name, fs::read(entry.path())?));
                }
            }
            files.sort();
            containers.push(Container { folder, version, files });
        }
        if containers.is_empty() {
            return Ok(None);
        }
        Story::of(&containers).map(Some)
    }

    /// The story made of `containers`.
    pub fn of(containers: &[Container]) -> io::Result<Story> {
        if containers.len() > MAX_CONTAINERS {
            return Err(bad("too many save containers"));
        }
        let mut out = MAGIC.to_vec();
        out.extend((containers.len() as u16).to_le_bytes());
        for c in containers {
            if !folder_ok(&c.folder) || c.files.len() > MAX_FILES {
                return Err(bad("a save container that cannot be sent"));
            }
            out.push(c.folder.len() as u8);
            out.extend(c.folder.as_bytes());
            out.extend(c.version.to_le_bytes());
            out.extend((c.files.len() as u16).to_le_bytes());
            for (name, bytes) in &c.files {
                if !file_ok(name) {
                    return Err(bad("a save file that cannot be sent"));
                }
                out.push(name.len() as u8);
                out.extend(name.as_bytes());
                out.extend((bytes.len() as u32).to_le_bytes());
                out.extend(bytes);
            }
            if out.len() > MAX_STORY {
                return Err(bad("the saves are too large to send"));
            }
        }
        Ok(Story::from_bytes(out))
    }

    /// The containers of the story, each name checked: `None` if the bytes
    /// are not a story (cut short, or a name that is none).
    pub fn containers(&self) -> Option<Vec<Container>> {
        let mut rest = self.bytes.strip_prefix(MAGIC.as_slice())?;
        let mut take = |n: usize| -> Option<&[u8]> {
            let (head, tail) = rest.split_at_checked(n)?;
            rest = tail;
            Some(head)
        };
        let count = u16::from_le_bytes(take(2)?.try_into().ok()?) as usize;
        if count > MAX_CONTAINERS {
            return None;
        }
        let mut containers = Vec::with_capacity(count);
        for _ in 0..count {
            let len = take(1)?[0] as usize;
            let folder = std::str::from_utf8(take(len)?).ok()?.to_owned();
            let version = u64::from_le_bytes(take(8)?.try_into().ok()?);
            let files_count = u16::from_le_bytes(take(2)?.try_into().ok()?) as usize;
            if !folder_ok(&folder) || is_settings(&folder) || files_count > MAX_FILES || version >= 1 << 60 {
                return None;
            }
            let mut files = Vec::with_capacity(files_count);
            for _ in 0..files_count {
                let len = take(1)?[0] as usize;
                let name = std::str::from_utf8(take(len)?).ok()?.to_owned();
                let size = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
                if !file_ok(&name) || files.iter().any(|(had, _)| *had == name) {
                    return None;
                }
                files.push((name, take(size)?.to_vec()));
            }
            if containers.iter().any(|c: &Container| c.folder.eq_ignore_ascii_case(&folder)) {
                return None;
            }
            containers.push(Container { folder, version, files });
        }
        rest.is_empty().then_some(containers)
    }

    /// How many parts the story travels in.
    pub fn parts(&self) -> u32 {
        self.bytes.len().div_ceil(PART) as u32
    }

    /// Part `index` of the story.
    pub fn part(&self, index: u32) -> Option<&[u8]> {
        let start = (index as usize).checked_mul(PART)?;
        (start < self.bytes.len()).then(|| &self.bytes[start..(start + PART).min(self.bytes.len())])
    }
}

/// Whose story it is and which, as kept in a small text file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The player whose story it is.
    pub name: String,
    pub id: [u8; 16],
    /// When it was fetched or put in place: `20261205-021500`, UTC.
    pub when: String,
    /// In place: a game has been run with it since (so the next time the
    /// game is closed, the player's own saves return).
    pub played: bool,
}

impl Record {
    fn text(&self) -> String {
        format!(
            "name={}\nid={}\nwhen={}\n{}",
            self.name,
            hex(&self.id),
            self.when,
            if self.played { "played=yes\n" } else { "" }
        )
    }

    fn read(file: &Path) -> Option<Record> {
        let text = fs::read_to_string(file).ok()?;
        let value = |name: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
                .map(str::trim)
        };
        Some(Record {
            name: value("name")?.to_owned(),
            id: unhex(value("id")?)?,
            when: value("when").unwrap_or_default().to_owned(),
            played: value("played") == Some("yes"),
        })
    }
}

/// Now, as `20261205-021500` (UTC).
pub fn stamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    stamp_of(seconds)
}

/// `seconds` since 1970 as `20261205-021500` (UTC).
fn stamp_of(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days since 1970-01-01 to a date of the calendar in use.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// A player's name as part of a folder's name.
fn safe(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(24)
        .collect();
    if safe.is_empty() { "player".into() } else { safe }
}

/// Copies a folder and everything in it.
fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Moves a folder: renamed where it can be (the same disk), else copied
/// whole and only then removed where it was.
fn move_dir(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_all(from, to)?;
    fs::remove_dir_all(from)
}

/// The oldest backups beyond the newest [`BACKUPS_KEPT`] go.
fn thin_backups(backups: &Path) {
    let mut all: Vec<PathBuf> = fs::read_dir(backups)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    all.sort();
    let extra = all.len().saturating_sub(BACKUPS_KEPT);
    for old in all.into_iter().take(extra) {
        let _ = fs::remove_dir_all(old);
    }
}

/// Keeps a fetched story ready beside the saves of `provider`, with whose
/// it is, until it is put in place.
pub fn keep_ready(provider: &Path, name: &str, story: &Story) -> io::Result<()> {
    let ours = title_of(provider)?;
    fs::create_dir_all(&ours)?;
    let aside = ours.join("ready.6ms.new");
    fs::write(&aside, &story.bytes)?;
    fs::rename(&aside, ours.join("ready.6ms"))?;
    let record = Record {
        name: name.to_owned(),
        id: story.id,
        when: stamp(),
        played: false,
    };
    fs::write(ours.join("ready.txt"), record.text())
}

/// The story kept ready beside the saves of `provider`, if one is.
pub fn ready(provider: &Path) -> Option<(Record, Story)> {
    let ours = title_of(provider).ok()?;
    let record = Record::read(&ours.join("ready.txt"))?;
    let story = Story::from_bytes(fs::read(ours.join("ready.6ms")).ok()?);
    (story.id == record.id && story.containers().is_some()).then_some((record, story))
}

/// Whose story is in place of the player's own at `provider`, if one is.
pub fn in_place(provider: &Path) -> Option<Record> {
    Record::read(&title_of(provider).ok()?.join("in-place.txt"))
}

/// Moves every container of `provider` but the settings' into `to`.
fn move_story_out(provider: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for (name, path) in containers_in(provider) {
        if !is_settings(&name) {
            move_dir(&path, &to.join(&name))?;
        }
    }
    Ok(())
}

/// Puts the story kept ready in place at `provider`: the player's own
/// saves are copied to a backup and moved aside first (a story of someone
/// else's already there is kept under `stories/` instead), and nothing is
/// deleted. Only while the game is closed.
pub fn put_in_place(provider: &Path) -> io::Result<Record> {
    let ours = title_of(provider)?;
    let (record, story) = ready(provider).ok_or_else(|| bad("no story is ready to be put in place"))?;
    let containers = story.containers().ok_or_else(|| bad("the story is not a whole one"))?;
    let now = stamp();
    // A copy of everything as it is, before anything moves.
    let backups = ours.join("backups");
    copy_all(provider, &backups.join(&now))?;
    thin_backups(&backups);
    let own = ours.join("own");
    match in_place(provider) {
        // Someone's story is there already: the player's own saves are
        // aside, and stay there.
        Some(had) => move_story_out(provider, &ours.join("stories").join(format!("{}-{now}", safe(&had.name))))?,
        None => {
            if fs::read_dir(&own).is_ok_and(|mut d| d.next().is_some()) {
                return Err(io::Error::other(
                    "saves are set aside already (6m/own) with no word of whose story is in place: nothing was changed",
                ));
            }
            move_story_out(provider, &own)?;
        }
    }
    // From here on the player's own saves are aside: say so first.
    let placed = Record {
        name: record.name,
        id: story.id,
        when: now,
        played: false,
    };
    fs::write(ours.join("in-place.txt"), placed.text())?;
    for container in &containers {
        let fresh = provider.join(format!("{}.6m-new", container.folder));
        let _ = fs::remove_dir_all(&fresh);
        let version = fresh.join(format!("v{}", container.version));
        fs::create_dir_all(&version)?;
        for (name, bytes) in &container.files {
            fs::write(version.join(name), bytes)?;
        }
        fs::rename(&fresh, provider.join(&container.folder))?;
    }
    let _ = fs::remove_file(ours.join("ready.6ms"));
    let _ = fs::remove_file(ours.join("ready.txt"));
    Ok(placed)
}

/// Puts the player's own saves back at `provider`: what is there of the
/// story played in goes under `stories/` (kept), and their own containers
/// return from where they were set aside. Only while the game is closed.
pub fn put_back(provider: &Path) -> io::Result<Record> {
    let ours = title_of(provider)?;
    let had = in_place(provider).ok_or_else(|| bad("the saves here are the player's own already"))?;
    let now = stamp();
    let backups = ours.join("backups");
    copy_all(provider, &backups.join(&now))?;
    thin_backups(&backups);
    move_story_out(provider, &ours.join("stories").join(format!("{}-{now}", safe(&had.name))))?;
    let own = ours.join("own");
    for entry in fs::read_dir(&own).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            move_dir(&entry.path(), &provider.join(entry.file_name()))?;
        }
    }
    fs::remove_file(ours.join("in-place.txt"))?;
    let _ = fs::remove_dir(&own);
    Ok(had)
}

/// Notes that a game runs with the story that is in place at `provider`:
/// from then on, the next time the game is closed the player's own saves
/// return by themselves ([`after_game`]).
pub fn mark_played(provider: &Path) -> io::Result<()> {
    let ours = title_of(provider)?;
    if let Some(mut record) = in_place(provider)
        && !record.played
    {
        record.played = true;
        fs::write(ours.join("in-place.txt"), record.text())?;
    }
    Ok(())
}

/// The app's small files, beside it: the answers it keeps (among them where
/// the game's saves are), and what it asks to be done to the saves once the
/// game has closed.
const ANSWERS_FILE: &str = "sixm.txt";
const AFTER_FILE: &str = "sixm-after.txt";
/// The answers' file as it was named while the project was called 6M.
const ANSWERS_FILE_BEFORE: &str = "6m.txt";

/// The answers a version from before the project's new name kept in the
/// app's folder become this version's, if it has none yet: so that what it
/// knows (among it where the game's saves are, which is what brings a
/// player's own saves back) is not lost with the name.
pub fn carry_over(app: &Path) {
    let (before, now) = (app.join(ANSWERS_FILE_BEFORE), app.join(ANSWERS_FILE));
    if !now.exists() && before.is_file() {
        let _ = fs::rename(before, now);
    }
}

/// A folder as the app wrote it, as this system names it. Inside Wine the
/// app writes Windows paths: `Z:\home\x` is `/home/x` to Linux; a path of
/// another drive has no plain name there.
pub fn native_path(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if cfg!(windows) {
        return Some(PathBuf::from(text));
    }
    let bytes = text.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return bytes[0]
            .eq_ignore_ascii_case(&b'z')
            .then(|| PathBuf::from(text[2..].replace('\\', "/")));
    }
    Some(PathBuf::from(text))
}

/// The value of `name` in `NAME=value` lines.
fn line_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

/// The app asks for the story kept ready at `saves` to be put in place once
/// the game has closed (`app` is the app's folder).
pub fn ask_place(app: &Path, saves: &str) -> io::Result<()> {
    fs::write(app.join(AFTER_FILE), format!("place={saves}\n"))
}

/// The app takes that back.
pub fn ask_nothing(app: &Path) {
    let _ = fs::remove_file(app.join(AFTER_FILE));
}

/// What was done to the saves once a game had closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// A story was put in place, as the player had asked.
    Placed(Record),
    /// The player's own saves were put back in place of the story played.
    Back(Record),
    /// A story is in place and no game has been run with it yet: it waits.
    Waiting(Record),
    /// Nothing was to be done.
    Nothing,
}

impl After {
    /// What to tell the player; empty when nothing was done.
    pub fn line(&self) -> String {
        match self {
            After::Placed(record) => format!(
                "{0}'s story is in place (your own saves are set aside, safe). Start your game and press Continue: you are in {0}'s story. Then start {1} again and join {0}. When you close the game after that, your own saves come back by themselves.",
                record.name,
                crate::NAME
            ),
            After::Back(record) => format!(
                "Your own saves are back, every file as it was. (What you played of {}'s story is kept, set aside.)",
                record.name
            ),
            After::Waiting(record) => format!(
                "{0}'s story is in place and waiting: start your game and press Continue, then start {1} again and join {0}.",
                record.name,
                crate::NAME
            ),
            After::Nothing => String::new(),
        }
    }
}

/// What is due to the saves now that no game runs, done without asking:
/// a story the player asked for is put in place; or, if a game has been
/// run with someone's story in place, the player's own saves are put back.
/// `app` is the app's folder (its files say what was asked and where the
/// saves are). Only while the game is closed.
pub fn after_game(app: &Path) -> io::Result<After> {
    carry_over(app);
    let asked = fs::read_to_string(app.join(AFTER_FILE)).unwrap_or_default();
    if let Some(saves) = line_value(&asked, "place") {
        let provider = native_path(saves).ok_or_else(|| bad("the saves folder has no name on this system"))?;
        let _ = fs::remove_file(app.join(AFTER_FILE));
        return put_in_place(&provider).map(After::Placed);
    }
    let answers = fs::read_to_string(app.join(ANSWERS_FILE)).unwrap_or_default();
    let Some(provider) = line_value(&answers, "saves").and_then(native_path) else {
        return Ok(After::Nothing);
    };
    match in_place(&provider) {
        Some(record) if record.played => put_back(&provider).map(After::Back),
        Some(record) => Ok(After::Waiting(record)),
        None => Ok(After::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title's folder with a provider holding `containers` (folder,
    /// version, the first blob's text) and the player's settings.
    fn title(root: &Path, containers: &[(&str, u64, &str)]) -> PathBuf {
        let provider = root.join("7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a");
        for (folder, version, text) in containers {
            let dir = provider.join(folder).join(format!("v{version}"));
            fs::create_dir_all(&dir).expect("dir");
            fs::write(dir.join("0"), text).expect("blob");
            fs::write(dir.join("1"), "small").expect("blob");
            fs::write(dir.join("manifest"), format!("{folder}\n")).expect("manifest");
        }
        provider
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("6m-story-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// What a provider holds: (folder, version, first blob) by folder.
    fn held(provider: &Path) -> Vec<(String, u64, String)> {
        containers_in(provider)
            .into_iter()
            .map(|(name, path)| {
                let (version, dir) = newest_version(&path).expect("a version");
                (name, version, fs::read_to_string(dir.join("0")).expect("blob"))
            })
            .collect()
    }

    #[test]
    fn a_story_is_the_newest_version_of_every_container_but_the_settings() {
        let root = scratch("pack");
        let provider = title(
            &root,
            &[
                ("SARC0015~f3ad", 661, "older autosave"),
                ("SARC0015~f3ad", 662, "autosave"),
                ("Player~333d", 108, "player"),
                ("SettingsProfileSettings~0b4e", 27, "my settings"),
            ],
        );
        // A version that was never committed is not one.
        fs::create_dir_all(provider.join("SARC0015~f3ad/v663.new")).expect("dir");
        let story = Story::pack(&provider).expect("read").expect("a story");
        let containers = story.containers().expect("whole");
        let seen: Vec<(&str, u64)> = containers.iter().map(|c| (c.folder.as_str(), c.version)).collect();
        assert_eq!(seen, [("Player~333d", 108), ("SARC0015~f3ad", 662)]);
        assert_eq!(containers[1].files[0], ("0".to_owned(), b"autosave".to_vec()));
        assert_eq!(containers[1].files.len(), 3);
        // The same saves are the same story; another save is another.
        assert_eq!(Story::pack(&provider).expect("read").expect("a story").id, story.id);
        let before = signature(&provider);
        title(&root, &[("SARC0015~f3ad", 663, "newer")]);
        assert_ne!(signature(&provider), before);
        assert_ne!(Story::pack(&provider).expect("read").expect("a story").id, story.id);
        assert_eq!(provider_under(&root).as_deref(), Some(provider.as_path()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn names_that_could_reach_elsewhere_are_not_a_story() {
        let container = |folder: &str, file: &str| Container {
            folder: folder.into(),
            version: 1,
            files: vec![(file.into(), vec![1, 2, 3])],
        };
        assert!(Story::of(&[container("SARC0000~ab", "0")]).is_ok());
        // A container whose name has a slash or a dot, as the layer writes it.
        assert!(Story::of(&[container("saves%2Fslot%2E1~0123456789abcdef", "0")]).is_ok());
        for (folder, file) in [
            ("..", "0"),
            ("a/b", "0"),
            ("a\\b", "0"),
            (".hidden", "0"),
            ("SARC 0000", "0"),
            ("SARC0000~ab", "../0"),
            ("SARC0000~ab", "evil.dll"),
            ("SARC0000~ab", ""),
        ] {
            assert!(Story::of(&[container(folder, file)]).is_err(), "{folder} {file}");
        }
        // The same names written straight into the bytes are refused too.
        let good = Story::of(&[container("SARC0000~ab", "0")]).expect("a story");
        let mut bytes = good.bytes.clone();
        let at = bytes.windows(4).position(|w| w == b"SARC").expect("the name");
        bytes[at..at + 2].copy_from_slice(b"..");
        assert!(Story::from_bytes(bytes).containers().is_none());
        assert!(Story::from_bytes(good.bytes[..good.bytes.len() - 1].to_vec()).containers().is_none());
        // Settings are never taken from a story.
        assert!(Story::of(&[container("SettingsProfileSettings~0b", "0")]).expect("packed").containers().is_none());
    }

    #[test]
    fn a_story_travels_in_parts() {
        let story = Story::from_bytes(vec![7u8; 2 * PART + 5]);
        assert_eq!(story.parts(), 3);
        assert_eq!(story.part(0).map(<[u8]>::len), Some(PART));
        assert_eq!(story.part(2).map(<[u8]>::len), Some(5));
        assert_eq!(story.part(3), None);
        assert_eq!(unhex(&hex(&story.id)), Some(story.id));
    }

    #[test]
    fn the_hosts_story_goes_in_and_the_players_own_comes_back_whole() {
        let (host_root, root) = (scratch("host"), scratch("guest"));
        let host = title(&host_root, &[("SARC0015~f3ad", 662, "the host's story"), ("Player~333d", 108, "host")]);
        let provider = title(
            &root,
            &[
                ("SARC0015~f3ad", 40, "my autosave"),
                ("SARC0003~aaaa", 2, "my manual save"),
                ("SettingsProfileSettings~0b4e", 27, "my settings"),
            ],
        );
        let own = held(&provider);
        let story = Story::pack(&host).expect("read").expect("a story");
        assert!(put_in_place(&provider).is_err(), "nothing ready yet");
        keep_ready(&provider, "Ann", &story).expect("kept");
        assert_eq!(ready(&provider).expect("ready").0.name, "Ann");
        assert_eq!(in_place(&provider), None);

        let placed = put_in_place(&provider).expect("in place");
        assert_eq!((placed.name.as_str(), placed.id), ("Ann", story.id));
        assert_eq!(in_place(&provider).expect("recorded").id, story.id);
        assert!(ready(&provider).is_none());
        assert_eq!(
            held(&provider),
            [
                ("Player~333d".to_owned(), 108, "host".to_owned()),
                ("SARC0015~f3ad".to_owned(), 662, "the host's story".to_owned()),
                ("SettingsProfileSettings~0b4e".to_owned(), 27, "my settings".to_owned()),
            ]
        );
        // The game saves while in the host's story: a new version there.
        title(&root, &[("SARC0015~f3ad", 663, "played on in the host's story")]);

        // On to another player's story: the own saves stay aside.
        let other = Story::of(&[Container {
            folder: "SARC0015~f3ad".into(),
            version: 9,
            files: vec![("0".into(), b"Bo's story".to_vec())],
        }])
        .expect("a story");
        keep_ready(&provider, "Bo", &other).expect("kept");
        put_in_place(&provider).expect("in place");
        assert_eq!(in_place(&provider).expect("recorded").name, "Bo");

        let had = put_back(&provider).expect("back");
        assert_eq!(had.name, "Bo");
        assert_eq!(held(&provider), own, "the player's own saves, every one as it was");
        assert_eq!(in_place(&provider), None);
        assert!(put_back(&provider).is_err(), "nothing to put back twice");
        // Nothing was deleted: both stories played in are kept, and copies
        // from before each change.
        let ours = title_of(&provider).expect("title");
        let stories: Vec<String> = fs::read_dir(ours.join("stories"))
            .expect("stories")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(stories.iter().any(|s| s.starts_with("Ann-")) && stories.iter().any(|s| s.starts_with("Bo-")), "{stories:?}");
        assert!(fs::read_dir(ours.join("backups")).expect("backups").count() >= 1);
        let _ = fs::remove_dir_all(host_root);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn answers_kept_under_the_earlier_name_stay_known() {
        let app = scratch("carry-app");
        fs::write(app.join("6m.txt"), "mode=j\nname=Ann\n").expect("answers");
        carry_over(&app);
        assert_eq!(fs::read_to_string(app.join("sixm.txt")).expect("carried"), "mode=j\nname=Ann\n");
        assert!(!app.join("6m.txt").exists());
        // Answers this version has already are not written over.
        fs::write(app.join("6m.txt"), "mode=h\n").expect("old");
        carry_over(&app);
        assert_eq!(fs::read_to_string(app.join("sixm.txt")).expect("kept"), "mode=j\nname=Ann\n");
    }

    #[test]
    fn once_the_game_is_closed_the_saves_change_by_themselves() {
        let (host_root, root, app) = (scratch("auto-host"), scratch("auto-guest"), scratch("auto-app"));
        let host = title(&host_root, &[("SARC0015~f3ad", 662, "the host's story")]);
        let provider = title(&root, &[("SARC0015~f3ad", 40, "my autosave"), ("SettingsProfileSettings~0b4e", 27, "mine")]);
        let own = held(&provider);
        let saves = provider.to_string_lossy().into_owned();
        // Nothing asked, nothing known: nothing done.
        assert_eq!(after_game(&app).expect("looked"), After::Nothing);
        fs::write(app.join("sixm.txt"), format!("mode=j\nsaves={saves}\n")).expect("answers");
        assert_eq!(after_game(&app).expect("looked"), After::Nothing);
        // The player asked for the host's story; the game closes.
        keep_ready(&provider, "Ann", &Story::pack(&host).expect("read").expect("a story")).expect("kept");
        ask_place(&app, &saves).expect("asked");
        assert!(matches!(after_game(&app).expect("placed"), After::Placed(r) if r.name == "Ann"));
        assert_eq!(held(&provider)[0].2, "the host's story");
        // No game has run with it yet: it waits, however often this looks.
        assert!(matches!(after_game(&app).expect("looked"), After::Waiting(r) if r.name == "Ann"));
        assert!(matches!(after_game(&app).expect("looked"), After::Waiting(_)));
        assert_eq!(held(&provider)[0].2, "the host's story");
        // A game runs with it; then it closes: the own saves return, unasked.
        mark_played(&provider).expect("marked");
        assert!(in_place(&provider).expect("recorded").played);
        let back = after_game(&app).expect("back");
        assert!(matches!(&back, After::Back(r) if r.name == "Ann"), "{back:?}");
        assert!(back.line().starts_with("Your own saves are back"));
        assert_eq!(held(&provider), own);
        assert_eq!(after_game(&app).expect("looked"), After::Nothing);
        // A request taken back is not carried out.
        keep_ready(&provider, "Ann", &Story::pack(&host).expect("read").expect("a story")).expect("kept");
        ask_place(&app, &saves).expect("asked");
        ask_nothing(&app);
        assert_eq!(after_game(&app).expect("looked"), After::Nothing);
        assert_eq!(held(&provider), own);
        for dir in [host_root, root, app] {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_path_from_inside_wine_is_named_as_the_system_names_it() {
        if cfg!(windows) {
            assert_eq!(native_path("C:\\Users\\x\\saves"), Some(PathBuf::from("C:\\Users\\x\\saves")));
        } else {
            assert_eq!(native_path("Z:\\home\\x\\my saves\\a"), Some(PathBuf::from("/home/x/my saves/a")));
            assert_eq!(native_path("z:\\home"), Some(PathBuf::from("/home")));
            assert_eq!(native_path("C:\\users\\x"), None);
            assert_eq!(native_path("/home/x/saves"), Some(PathBuf::from("/home/x/saves")));
        }
        assert_eq!(native_path("  "), None);
    }

    #[test]
    fn dates_are_written_as_the_calendar_has_them() {
        assert_eq!(stamp_of(0), "19700101-000000");
        assert_eq!(stamp_of(951_782_400), "20000229-000000");
        assert_eq!(stamp_of(1_796_437_800), "20261205-023000");
    }
}
