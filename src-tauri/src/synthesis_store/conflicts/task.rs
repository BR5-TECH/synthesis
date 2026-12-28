//! CFR-FR-DIPG: the join of one task: its folder, its record, its text, and its
//! images. A task keeps its id, so a move or a new name on one side and new text on
//! the other one fit together.

use std::collections::{BTreeMap, BTreeSet};

use git2::Repository;
use serde_json::{json, Value};

use super::pieces::{outcome, Clash, Outcome, Piece, PieceKind, Place};
use super::tree::{text_of, whole, File, Unit, UnitKind};
use super::{table, text};
use crate::tasks::proof::{PROOF_PAGE_FILE, PROOF_RECORD_FILE};
use crate::tasks::RECORD_FILE;

/// The folder of the text and the images of a task.
const FILES: &str = "files/";
/// The keys of the record that the join reads.
const NAME: &str = "name";
const PROMPT: &str = "promptPath";
const STATUS: &str = "status";
/// The stored status of an implemented task.
const IMPLEMENTED: &str = "graduated";

/// The key of the folder of a task as a piece.
pub const FOLDER_KEY: &str = "folder";
/// The key of its text as a piece.
pub const TEXT_KEY: &str = "text";

/// One version of a task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub dir: String,
    /// The files, by their path in the folder of the task.
    pub files: BTreeMap<String, File>,
}

impl Side {
    fn record(&self, repo: &Repository) -> Option<String> {
        text_of(repo, self.files.get(RECORD_FILE)?.0)
    }

    /// The path of the text from the root of the repository.
    pub fn text_path(&self, repo: &Repository) -> Option<String> {
        Some(format!("{}/{}", self.dir, self.prompt(&self.record(repo)?)?))
    }

    /// The path of the text in the folder of the task. A record of an older build does
    /// not name it, and then it is the one text that the task has.
    fn prompt(&self, record: &str) -> Option<String> {
        if let Some(name) = word(record, PROMPT) {
            let path = format!("{FILES}{name}");
            return self.files.contains_key(&path).then_some(path);
        }
        let is_text = |rel: &&String| rel.starts_with(FILES) && rel.ends_with(".md");
        let mut texts = self.files.keys().filter(is_text);
        texts.next().filter(|_| texts.next().is_none()).cloned()
    }
}

fn word(record: &str, key: &str) -> Option<String> {
    table::get(record, &[key.to_string()])?.as_str().map(str::to_string)
}

/// The folder of the author that holds the task.
pub fn folder_of(dir: &str) -> String {
    const ROOT: &str = ".synthesis/drafts/";
    let inside = dir.rfind(ROOT).map_or(dir, |at| &dir[at + ROOT.len()..]);
    inside.rsplit_once('/').map_or(String::new(), |(folder, _)| folder.to_string())
}

/// The unit of a task, with its name.
pub fn unit(repo: &Repository, id: &str, side: Option<&Side>) -> Unit {
    let name = side.and_then(|side| side.record(repo)).and_then(|record| word(&record, NAME));
    Unit {
        kind: UnitKind::Task,
        id: Some(id.to_string()),
        name: name.unwrap_or_default(),
        path: side.map(|side| side.dir.clone()).unwrap_or_default(),
    }
}

/// The joined task, and each piece with two values with the mark that the value of
/// this computer stays in use.
#[derive(Debug, Default)]
pub struct Joined {
    pub side: Option<Side>,
    pub found: Vec<(Clash, bool)>,
    pub fitted: usize,
}

/// Join a task that both sides changed.
pub fn join(
    repo: &Repository,
    id: &str,
    before: Option<&Side>,
    here: Option<&Side>,
    there: Option<&Side>,
) -> Result<Joined, git2::Error> {
    let (Some(h), Some(t)) = (here, there) else {
        // CFR-FR-HESI: one side deleted what the other one changed.
        let clash = Clash {
            piece: Piece::new(PieceKind::Presence, &[]),
            before: before.map(|side| task_value(repo, id, side)),
            here: here.map(|side| task_value(repo, id, side)),
            there: there.map(|side| task_value(repo, id, side)),
        };
        return Ok(Joined { side: there.cloned(), found: vec![(clash, false)], fitted: 0 });
    };
    let empty = Side::default();
    let b = before.unwrap_or(&empty);
    let mut work = Work { repo, out: Joined::default(), files: BTreeMap::new() };
    let dir = work.folder(b, h, t);
    let done = work.record_and_text(b, h, t)?;
    work.proof(h, t);
    let rels: BTreeSet<&String> = h.files.keys().chain(t.files.keys()).collect();
    for rel in rels.into_iter().filter(|rel| !done.contains(*rel)) {
        work.file(rel, b.files.get(rel), h.files.get(rel), t.files.get(rel));
    }
    work.out.side = Some(Side { dir, files: work.files });
    Ok(work.out)
}

/// A whole task as a value: its name, its folder, its text, and its files, from
/// which a decision can put it back.
pub fn task_value(repo: &Repository, id: &str, side: &Side) -> Value {
    let record = side.record(repo).unwrap_or_default();
    let prompt = side.prompt(&record).and_then(|path| text_of(repo, side.files[&path].0));
    let is_public = |rel: &str| crate::synthesis_store::shares::is_public(id, rel);
    let files: BTreeMap<&String, String> = side
        .files
        .iter()
        .filter(|(rel, _)| is_public(rel))
        .map(|(rel, (id, _))| (rel, id.to_string()))
        .collect();
    json!({
        "name": word(&record, NAME), "folder": folder_of(&side.dir), "dir": side.dir,
        "text": prompt, "files": files,
    })
}

struct Work<'a> {
    repo: &'a Repository,
    out: Joined,
    files: BTreeMap<String, File>,
}

impl Work<'_> {
    fn found(&mut self, clash: Clash) {
        self.out.found.push((clash, false));
    }

    fn folder(&mut self, b: &Side, h: &Side, t: &Side) -> String {
        match outcome(&b.dir, &h.dir, &t.dir) {
            Outcome::Same => h.dir.clone(),
            Outcome::Here => {
                self.out.fitted += 1;
                h.dir.clone()
            }
            Outcome::There => {
                self.out.fitted += 1;
                t.dir.clone()
            }
            Outcome::Clash => {
                let value = |side: &Side| Some(Value::from(folder_of(&side.dir)));
                self.found(Clash {
                    piece: Piece::new(PieceKind::Place, &[FOLDER_KEY]),
                    before: value(b).filter(|_| !b.dir.is_empty()),
                    here: value(h),
                    there: value(t),
                });
                t.dir.clone()
            }
        }
    }

    /// The record and the text, which go together: the name of a task gives its
    /// text the file name. Answers the paths that are done. A task whose record
    /// cannot be read joins file by file.
    fn record_and_text(
        &mut self,
        b: &Side,
        h: &Side,
        t: &Side,
    ) -> Result<BTreeSet<String>, git2::Error> {
        let records =
            (b.record(self.repo).unwrap_or_default(), h.record(self.repo), t.record(self.repo));
        let (rb, Some(rh), Some(rt)) = records else { return Ok(BTreeSet::new()) };
        let Some(joined) = table::join(&rb, &rh, &rt) else { return Ok(BTreeSet::new()) };
        let (Some(ph), Some(pt)) = (h.prompt(&rh), t.prompt(&rt)) else {
            return Ok(BTreeSet::new());
        };
        self.out.fitted += joined.fitted;
        let mut record = joined.text;
        // The path of the text follows the name.
        let from_here = word(&record, NAME) == word(&rh, NAME);
        let path = if from_here { &ph } else { &pt };
        let kept = Value::from(path.trim_start_matches(FILES));
        if word(&record, PROMPT).is_some() {
            record = table::put(&record, &[PROMPT.to_string()], Some(&kept)).unwrap_or(record);
        }
        let is_path = |clash: &Clash| clash.piece.key == [PROMPT];
        joined.clashes.into_iter().filter(|clash| !is_path(clash)).for_each(|c| self.found(c));

        let pb = b.prompt(&rb);
        let content = |side: &Side, path: &String| text_of(self.repo, side.files[path].0);
        let texts = (
            pb.as_ref().map_or(Some(String::new()), |p| content(b, p)),
            content(h, &ph),
            content(t, &pt),
        );
        let (Some(tb), Some(th), Some(tt)) = texts else { return Ok(BTreeSet::new()) };
        let is_done = |record: &str| word(record, STATUS).as_deref() == Some(IMPLEMENTED);
        let (done_here, done_there) =
            (is_done(&rh) && !is_done(&rb), is_done(&rt) && !is_done(&rb));
        let has_edits = match (done_here, done_there) {
            (false, true) => th != tb,
            (true, false) => tt != tb,
            _ => false,
        };
        let text = if has_edits && th != tt {
            // CFR-FR-GLLW: the text of an implemented task stays as it was built.
            let value = |text: &str| Some(Value::from(text));
            let clash = Clash {
                piece: Piece::new(PieceKind::Edits, &[TEXT_KEY]),
                before: value(&tb),
                here: value(&th),
                there: value(&tt),
            };
            self.out.found.push((clash, done_here));
            if done_here {
                th
            } else {
                tt
            }
        } else {
            let joined = text::join(&tb, &th, &tt);
            if th != tb && tt != tb && th != tt {
                self.out.fitted += usize::from(joined.text != tt);
            } else if th != tt {
                self.out.fitted += 1;
            }
            for passage in joined.passages {
                let place = Place { text: joined.text.clone(), span: passage.place };
                let value = |text: String| Some(Value::from(text));
                self.found(Clash {
                    piece: Piece {
                        passage: Some(place),
                        ..Piece::new(PieceKind::Text, &[TEXT_KEY])
                    },
                    before: value(passage.before),
                    here: value(passage.here),
                    there: value(passage.there),
                });
            }
            joined.text
        };
        let mode = t.files[RECORD_FILE].1;
        self.files.insert(RECORD_FILE.into(), (self.repo.blob(record.as_bytes())?, mode));
        self.files.insert(path.clone(), (self.repo.blob(text.as_bytes())?, mode));
        Ok([Some(RECORD_FILE.to_string()), pb, Some(ph), Some(pt)].into_iter().flatten().collect())
    }

    /// CFR-FR-EGUV: the page and the record of a proof come from the newer one.
    fn proof(&mut self, h: &Side, t: &Side) {
        let saved = |side: &Side| {
            let record = text_of(self.repo, side.files.get(PROOF_RECORD_FILE)?.0)?;
            word(&record, "saved_at")
        };
        let newer = if saved(h) > saved(t) { h } else { t };
        for rel in [PROOF_PAGE_FILE, PROOF_RECORD_FILE] {
            if let Some(file) = newer.files.get(rel) {
                self.files.insert(rel.into(), *file);
            }
        }
    }

    /// An image, or another file of the task.
    fn file(&mut self, rel: &str, b: Option<&File>, h: Option<&File>, t: Option<&File>) {
        if [PROOF_PAGE_FILE, PROOF_RECORD_FILE].contains(&rel) {
            return;
        }
        let kept = match outcome(&b, &h, &t) {
            Outcome::Same => h,
            Outcome::Here => {
                self.out.fitted += 1;
                h
            }
            Outcome::There => {
                self.out.fitted += 1;
                t
            }
            Outcome::Clash => {
                let is_image = is_image_name(rel);
                let kind = if is_image { PieceKind::Image } else { PieceKind::File };
                let clash = whole(self.repo, kind, &[rel], b.copied(), h.copied(), t.copied());
                self.found(clash);
                t
            }
        };
        if let Some(file) = kept {
            self.files.insert(rel.to_string(), *file);
        }
    }
}

/// Whether a file of a task is an image, by the types that a task can hold.
fn is_image_name(rel: &str) -> bool {
    let ending = rel.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    matches!(
        ending.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp")
    )
}
