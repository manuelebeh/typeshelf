//! What belongs to this computer and never travels with a library: which files are activated,
//! which libraries are known here, a few settings and a cache of the installed fonts.

use crate::fonts::{CachedFile, ScanCache};
use crate::model::Scope;
use crate::traits::Traits;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

pub const CURRENT_LIBRARY: &str = "current_library";
pub const DEVICE_NAME: &str = "device_name";
const SYSTEM_CACHE_VERSION: &str = "system_cache_version";

/// A library this computer has opened.
#[derive(Debug, Clone)]
pub struct KnownLibrary {
    pub id: String,
    pub path: PathBuf,
    /// Names this computer's journal in that library.
    pub device_id: String,
}

/// The measures of one face, and the state of the file they were taken from.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedTraits {
    /// Modification time in nanoseconds.
    pub modified: i64,
    pub size: u64,
    pub traits: Traits,
}

/// What happened to a font: turned on by hand, turned on because a document asked, or applied in an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Use {
    Activated,
    Auto,
    Applied,
}

impl Use {
    fn as_str(self) -> &'static str {
        match self {
            Use::Activated => "activated",
            Use::Auto => "auto",
            Use::Applied => "applied",
        }
    }

    fn parse(s: &str) -> Use {
        match s {
            "auto" => Use::Auto,
            "applied" => Use::Applied,
            _ => Use::Activated,
        }
    }
}

/// One use of a font, to record.
#[derive(Debug, Clone)]
pub struct UsageEvent {
    pub ps_name: String,
    pub family: String,
    pub kind: Use,
    /// The application that asked or received it; empty for Typeshelf itself.
    pub app: String,
    pub at: i64,
}

/// The last use of a font.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRow {
    pub ps_name: String,
    pub family: String,
    pub kind: Use,
    pub app: String,
    pub at: i64,
}

/// How often documents had fonts turned on for them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // read by Insights in a later change
pub struct AutoCount {
    /// Distinct fonts, over the period.
    pub fonts: usize,
    pub events: usize,
    /// Every one still remembered.
    pub total: usize,
}

/// The journal is kept this long, and to this many lines.
const USAGE_DAYS: i64 = 180;
const USAGE_LINES: i64 = 5000;

/// (file path, face index) → what was measured there.
pub type TraitCache = HashMap<(String, u32), CachedTraits>;

pub struct MachineDb {
    conn: Connection,
}

impl MachineDb {
    pub fn open(path: &Path) -> R<MachineDb> {
        let conn = Connection::open(path).map_err(err)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS activation (path TEXT PRIMARY KEY, scope TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS auto_activated (path TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS extracted (file TEXT PRIMARY KEY, path TEXT NOT NULL, face_index INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS library (
                 id TEXT PRIMARY KEY,
                 path TEXT NOT NULL,
                 device_id TEXT NOT NULL,
                 last_opened INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS trait_cache (
                 path TEXT NOT NULL,
                 face_index INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 version INTEGER NOT NULL,
                 traits TEXT NOT NULL,
                 PRIMARY KEY (path, face_index)
             );
             CREATE TABLE IF NOT EXISTS usage (
                 ps_name TEXT NOT NULL,
                 family TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 app TEXT NOT NULL,
                 at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS usage_at ON usage (at);
             CREATE TABLE IF NOT EXISTS system_cache (
                 path TEXT PRIMARY KEY,
                 modified INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 faces TEXT NOT NULL
             );",
        )
        .map_err(err)?;
        Ok(MachineDb { conn })
    }

    // ---- Activation ----

    pub fn activation(&self) -> R<HashMap<String, Scope>> {
        let mut stmt = self.conn.prepare("SELECT path, scope FROM activation").map_err(err)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, Scope::parse(&r.get::<_, String>(1)?)))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    pub fn scope_of(&self, path: &str) -> R<Scope> {
        let scope: Option<String> =
            self.conn.query_row("SELECT scope FROM activation WHERE path = ?1", [path], |r| r.get(0)).optional().map_err(err)?;
        Ok(scope.map_or(Scope::None, |s| Scope::parse(&s)))
    }

    pub fn set_scope(&self, path: &str, scope: Scope) -> R<()> {
        if scope == Scope::None {
            self.conn.execute("DELETE FROM auto_activated WHERE path = ?1", [path]).map_err(err)?;
            self.conn.execute("DELETE FROM activation WHERE path = ?1", [path])
        } else {
            self.conn.execute(
                "INSERT INTO activation (path, scope) VALUES (?1, ?2)
                 ON CONFLICT(path) DO UPDATE SET scope = excluded.scope",
                params![path, scope.as_str()],
            )
        }
        .map(|_| ())
        .map_err(err)
    }

    // ---- Fonts a document turned on by itself ----

    /// Remembers that a plugin turned `path` on when a document opened. Turning it off, by
    /// anyone, forgets it.
    pub fn mark_auto(&self, path: &str) -> R<()> {
        self.conn.execute("INSERT OR IGNORE INTO auto_activated (path) VALUES (?1)", [path]).map(|_| ()).map_err(err)
    }

    /// The paths a plugin turned on by itself and that are still on.
    pub fn auto_activated(&self) -> R<Vec<String>> {
        let mut stmt =
            self.conn.prepare("SELECT a.path FROM auto_activated a JOIN activation s ON s.path = a.path ORDER BY a.path").map_err(err)?;
        let rows = stmt.query_map([], |r| r.get(0)).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // ---- Styles of collections activated on their own ----

    /// Remembers that `file` holds face `face_index` of the collection `path`.
    pub fn set_extracted(&self, file: &str, path: &str, face_index: u32) -> R<()> {
        self.conn
            .execute(
                "INSERT INTO extracted (file, path, face_index) VALUES (?1, ?2, ?3)
                 ON CONFLICT(file) DO UPDATE SET path = excluded.path, face_index = excluded.face_index",
                params![file, path, face_index],
            )
            .map(|_| ())
            .map_err(err)
    }

    pub fn forget_extracted(&self, file: &str) -> R<()> {
        self.conn.execute("DELETE FROM extracted WHERE file = ?1", [file]).map(|_| ()).map_err(err)
    }

    /// The standalone files made from the faces of a collection: (file, face index).
    pub fn extracted_of(&self, path: &str) -> R<Vec<(String, u32)>> {
        let mut stmt = self.conn.prepare("SELECT file, face_index FROM extracted WHERE path = ?1").map_err(err)?;
        let rows = stmt.query_map([path], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// Every standalone file: (file, collection, face index).
    pub fn extracted_all(&self) -> R<Vec<(String, String, u32)>> {
        let mut stmt = self.conn.prepare("SELECT file, path, face_index FROM extracted").map_err(err)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // ---- Usage ----

    /// Adds uses to the journal, and drops what is too old or beyond the line limit.
    pub fn record_usage(&self, events: &[UsageEvent]) -> R<()> {
        let Some(latest) = events.iter().map(|e| e.at).max() else { return Ok(()) };
        let mut insert =
            self.conn.prepare("INSERT INTO usage (ps_name, family, kind, app, at) VALUES (?1, ?2, ?3, ?4, ?5)").map_err(err)?;
        for e in events {
            insert.execute(params![e.ps_name, e.family, e.kind.as_str(), e.app, e.at]).map_err(err)?;
        }
        self.conn.execute("DELETE FROM usage WHERE at < ?1", [latest - USAGE_DAYS * 86400]).map_err(err)?;
        self.conn
            .execute("DELETE FROM usage WHERE rowid NOT IN (SELECT rowid FROM usage ORDER BY at DESC, rowid DESC LIMIT ?1)", [USAGE_LINES])
            .map_err(err)?;
        Ok(())
    }

    /// The last use of each font since `since`, most recent first.
    pub fn recent_usage(&self, since: i64) -> R<Vec<UsageRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT ps_name, family, kind, app, MAX(at) AS last FROM usage WHERE at >= ?1
                 GROUP BY ps_name ORDER BY last DESC, ps_name",
            )
            .map_err(err)?;
        let rows = stmt
            .query_map([since], |r| {
                Ok(UsageRow {
                    ps_name: r.get(0)?,
                    family: r.get(1)?,
                    kind: Use::parse(&r.get::<_, String>(2)?),
                    app: r.get(3)?,
                    at: r.get(4)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// The fonts turned on for documents since `since`.
    #[allow(dead_code)] // read by Insights in a later change
    pub fn auto_count(&self, since: i64) -> R<AutoCount> {
        let count = |sql: &str, args: &[i64]| -> R<usize> {
            self.conn.query_row(sql, rusqlite::params_from_iter(args), |r| r.get::<_, i64>(0)).map(|n| n as usize).map_err(err)
        };
        Ok(AutoCount {
            fonts: count("SELECT COUNT(DISTINCT ps_name) FROM usage WHERE kind = 'auto' AND at >= ?1", &[since])?,
            events: count("SELECT COUNT(*) FROM usage WHERE kind = 'auto' AND at >= ?1", &[since])?,
            total: count("SELECT COUNT(*) FROM usage WHERE kind = 'auto'", &[])?,
        })
    }

    // ---- Settings ----

    pub fn setting(&self, key: &str) -> R<Option<String>> {
        self.conn.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional().map_err(err)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> R<()> {
        self.conn
            .execute(
                "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// The name other computers see next to what this one imported.
    pub fn device_name(&self) -> R<String> {
        if let Some(name) = self.setting(DEVICE_NAME)? {
            return Ok(name);
        }
        let host = gethostname::gethostname().to_string_lossy().into_owned();
        let name = host.strip_suffix(".local").unwrap_or(&host).to_string();
        let name = if name.is_empty() { "Computer".into() } else { name };
        self.set_setting(DEVICE_NAME, &name)?;
        Ok(name)
    }

    // ---- Installed fonts ----

    /// What the last scan of the system folders found. Another version of the application may
    /// read fonts differently, so it starts from nothing.
    pub fn system_cache(&self, version: &str) -> R<ScanCache> {
        if self.setting(SYSTEM_CACHE_VERSION)?.as_deref() != Some(version) {
            self.conn.execute("DELETE FROM system_cache", []).map_err(err)?;
            self.set_setting(SYSTEM_CACHE_VERSION, version)?;
        }
        let mut stmt = self.conn.prepare("SELECT path, modified, size, faces FROM system_cache").map_err(err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))
            .map_err(err)?;
        let mut cache = ScanCache::new();
        for row in rows {
            let (path, modified, size, faces) = row.map_err(err)?;
            // A row that cannot be read is simply scanned again.
            if let Ok(faces) = serde_json::from_str(&faces) {
                cache.insert(path, CachedFile { modified, size: size as u64, faces });
            }
        }
        Ok(cache)
    }

    pub fn update_system_cache(&self, read: &ScanCache, gone: &[String]) -> R<()> {
        if read.is_empty() && gone.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(err)?;
        for path in gone {
            tx.execute("DELETE FROM system_cache WHERE path = ?1", [path]).map_err(err)?;
        }
        for (path, file) in read {
            let faces = serde_json::to_string(&file.faces).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT OR REPLACE INTO system_cache (path, modified, size, faces) VALUES (?1, ?2, ?3, ?4)",
                params![path, file.modified, file.size as i64, faces],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    // ---- Measures of the library fonts ----

    /// What was measured on library files. Measures of another version of the formulas are dropped.
    pub fn trait_cache(&self, version: u32) -> R<TraitCache> {
        self.conn.execute("DELETE FROM trait_cache WHERE version <> ?1", [version]).map_err(err)?;
        let mut stmt = self.conn.prepare("SELECT path, face_index, modified, size, traits FROM trait_cache").map_err(err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, String>(4)?))
            })
            .map_err(err)?;
        let mut cache = TraitCache::new();
        for row in rows {
            let (path, index, modified, size, traits) = row.map_err(err)?;
            // A row that cannot be read is simply measured again.
            if let Ok(traits) = serde_json::from_str(&traits) {
                cache.insert((path, index), CachedTraits { modified, size: size as u64, traits });
            }
        }
        Ok(cache)
    }

    pub fn update_trait_cache(&self, version: u32, measured: &TraitCache) -> R<()> {
        if measured.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(err)?;
        for ((path, index), entry) in measured {
            let traits = serde_json::to_string(&entry.traits).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT OR REPLACE INTO trait_cache (path, face_index, modified, size, version, traits) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![path, index, entry.modified, entry.size as i64, version, traits],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    // ---- Known libraries ----

    /// Most recently opened first.
    pub fn libraries(&self) -> R<Vec<KnownLibrary>> {
        let mut stmt = self.conn.prepare("SELECT id, path, device_id FROM library ORDER BY last_opened DESC, path").map_err(err)?;
        let rows = stmt.query_map([], known_from_row).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    pub fn library(&self, id: &str) -> R<Option<KnownLibrary>> {
        self.conn.query_row("SELECT id, path, device_id FROM library WHERE id = ?1", [id], known_from_row).optional().map_err(err)
    }

    /// Records that a library was opened at `path`, keeping its device id if it is known.
    pub fn remember(&self, id: &str, path: &Path, device_id: &str, now: i64) -> R<()> {
        self.conn
            .execute(
                "INSERT INTO library (id, path, device_id, last_opened) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET path = excluded.path, last_opened = excluded.last_opened",
                params![id, path.to_string_lossy(), device_id, now],
            )
            .map(|_| ())
            .map_err(err)
    }

    pub fn set_device(&self, id: &str, device_id: &str) -> R<()> {
        self.conn.execute("UPDATE library SET device_id = ?1 WHERE id = ?2", params![device_id, id]).map(|_| ()).map_err(err)
    }

    pub fn forget(&self, id: &str) -> R<()> {
        self.conn.execute("DELETE FROM library WHERE id = ?1", [id]).map(|_| ()).map_err(err)
    }
}

fn known_from_row(r: &rusqlite::Row) -> rusqlite::Result<KnownLibrary> {
    Ok(KnownLibrary { id: r.get(0)?, path: PathBuf::from(r.get::<_, String>(1)?), device_id: r.get(2)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> MachineDb {
        MachineDb::open(&std::env::temp_dir().join(format!("typeshelf-machine-{}.sqlite", uuid::Uuid::new_v4()))).unwrap()
    }

    #[test]
    fn keeps_the_system_cache_of_one_version() {
        let db = temp();
        assert!(db.system_cache("1").unwrap().is_empty());
        let file = CachedFile { modified: 5, size: 10, faces: Vec::new() };
        let read = ScanCache::from([("/a.ttf".to_string(), file.clone()), ("/b.ttf".to_string(), file)]);
        db.update_system_cache(&read, &[]).unwrap();
        db.update_system_cache(&ScanCache::new(), &["/b.ttf".into()]).unwrap();
        let cache = db.system_cache("1").unwrap();
        assert_eq!(cache.keys().collect::<Vec<_>>(), ["/a.ttf"]);
        assert_eq!((cache["/a.ttf"].modified, cache["/a.ttf"].size), (5, 10));
        assert!(db.system_cache("2").unwrap().is_empty());
    }

    #[test]
    fn keeps_the_measures_of_one_version() {
        let db = temp();
        assert!(db.trait_cache(1).unwrap().is_empty());
        let entry = CachedTraits {
            modified: 7,
            size: 20,
            traits: Traits { category: "serif".into(), subclass: Some("didone".into()), ..Traits::default() },
        };
        db.update_trait_cache(1, &TraitCache::from([(("/a.ttf".to_string(), 0), entry.clone())])).unwrap();
        // Written again: the latest wins.
        let newer = CachedTraits { modified: 8, ..entry.clone() };
        db.update_trait_cache(1, &TraitCache::from([(("/a.ttf".to_string(), 0), newer.clone())])).unwrap();
        assert_eq!(db.trait_cache(1).unwrap().get(&("/a.ttf".to_string(), 0)), Some(&newer));
        // Another version of the formulas starts from nothing.
        assert!(db.trait_cache(2).unwrap().is_empty());
        assert!(db.trait_cache(1).unwrap().is_empty());
    }

    #[test]
    fn keeps_activation_settings_and_libraries() {
        let db = temp();
        db.set_scope("/a.ttf", Scope::Temporary).unwrap();
        db.set_scope("/a.ttf", Scope::Persistent).unwrap();
        assert_eq!(db.scope_of("/a.ttf").unwrap(), Scope::Persistent);
        db.set_scope("/a.ttf", Scope::None).unwrap();
        assert!(db.activation().unwrap().is_empty());

        assert_eq!(db.setting("x").unwrap(), None);
        db.set_setting("x", "1").unwrap();
        db.set_setting("x", "2").unwrap();
        assert_eq!(db.setting("x").unwrap().as_deref(), Some("2"));
        assert!(!db.device_name().unwrap().is_empty());

        db.remember("l1", Path::new("/one"), "d1", 1).unwrap();
        db.remember("l2", Path::new("/two"), "d2", 2).unwrap();
        // Reopening elsewhere keeps the device id.
        db.remember("l1", Path::new("/moved"), "other", 3).unwrap();
        let again = db.library("l1").unwrap().unwrap();
        assert_eq!((again.device_id.as_str(), again.path), ("d1", PathBuf::from("/moved")));
        assert_eq!(db.libraries().unwrap().iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["l1", "l2"]);
        db.forget("l1").unwrap();
        assert!(db.library("l1").unwrap().is_none());
    }

    #[test]
    fn keeps_the_last_use_of_each_font() {
        let db = temp();
        let event = |name: &str, kind, app: &str, at| UsageEvent { ps_name: name.into(), family: "Fam".into(), kind, app: app.into(), at };
        db.record_usage(&[event("A", Use::Activated, "", 100), event("B", Use::Auto, "Photoshop", 150)]).unwrap();
        db.record_usage(&[event("A", Use::Applied, "Photoshop", 200), event("B", Use::Auto, "Sketch", 160)]).unwrap();

        let recent = db.recent_usage(0).unwrap();
        assert_eq!(
            recent.iter().map(|r| (r.ps_name.as_str(), r.kind, r.at)).collect::<Vec<_>>(),
            [("A", Use::Applied, 200), ("B", Use::Auto, 160)]
        );
        assert_eq!(recent[1].app, "Sketch");
        assert_eq!(db.recent_usage(180).unwrap().len(), 1);

        assert_eq!(db.auto_count(0).unwrap(), AutoCount { fonts: 1, events: 2, total: 2 });
        assert_eq!(db.auto_count(155).unwrap(), AutoCount { fonts: 1, events: 1, total: 2 });
    }

    #[test]
    fn forgets_old_and_excess_uses() {
        let db = temp();
        let event = |at| UsageEvent { ps_name: format!("F{at}"), family: "Fam".into(), kind: Use::Activated, app: String::new(), at };
        let day = 86400;
        db.record_usage(&[event(1)]).unwrap();
        // Months later, the first one is gone.
        db.record_usage(&[event(1 + 200 * day)]).unwrap();
        assert_eq!(db.recent_usage(0).unwrap().len(), 1);

        let many: Vec<_> = (0..USAGE_LINES + 20).map(|i| event(300 * day + i)).collect();
        db.record_usage(&many).unwrap();
        let total: i64 = db.conn.query_row("SELECT COUNT(*) FROM usage", [], |r| r.get(0)).unwrap();
        assert_eq!(total, USAGE_LINES);
        // The newest stay.
        assert_eq!(db.recent_usage(0).unwrap()[0].at, 300 * day + USAGE_LINES + 19);
    }
}
