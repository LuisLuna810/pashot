//! Historial de capturas en SQLite.
use std::path::{Path, PathBuf};

pub struct Db(pub rusqlite::Connection);

pub struct NewCapture {
    pub path: PathBuf,
    pub original_path: PathBuf,
    pub thumb_path: Option<PathBuf>,
    pub created_at_ms: i64,
    pub width: u32,
    pub height: u32,
    pub monitor: String,
    pub annotations: String,
}

#[allow(dead_code)] // leído por el historial (fase 2)
#[derive(Debug)]
pub struct CaptureRow {
    pub id: i64,
    pub path: PathBuf,
    pub thumb_path: Option<PathBuf>,
    pub created_at_ms: i64,
    pub width: u32,
    pub height: u32,
    pub monitor: Option<String>,
    pub app_id: Option<String>,
    pub window_title: Option<String>,
    pub note: Option<String>,
    pub original_path: PathBuf,
    pub annotations: Option<String>,
    pub edited_at_ms: Option<i64>,
}

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE captures (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL,
        thumb_path TEXT,
        created_at INTEGER NOT NULL,
        width INTEGER,
        height INTEGER,
        monitor TEXT,
        app_id TEXT,
        window_title TEXT,
        note TEXT,
        original_path TEXT NOT NULL,
        annotations TEXT,
        edited_at INTEGER
    );
    CREATE INDEX idx_captures_created_at ON captures(created_at);
    CREATE INDEX idx_captures_app_id ON captures(app_id);",
];

fn path_to_sql(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::migrate(rusqlite::Connection::open(path)?)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn open_in_memory() -> anyhow::Result<Db> {
        Self::migrate(rusqlite::Connection::open_in_memory()?)
    }

    fn migrate(mut conn: rusqlite::Connection) -> anyhow::Result<Db> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(Db(conn))
    }

    pub fn insert(&self, c: &NewCapture) -> anyhow::Result<i64> {
        self.0.execute(
            "INSERT INTO captures (path, original_path, thumb_path, created_at, width, height, monitor, annotations)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                path_to_sql(&c.path),
                path_to_sql(&c.original_path),
                c.thumb_path.as_deref().map(path_to_sql),
                c.created_at_ms,
                c.width,
                c.height,
                c.monitor,
                c.annotations,
            ],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn set_thumb(&self, id: i64, p: &Path) -> anyhow::Result<()> {
        self.0.execute("UPDATE captures SET thumb_path = ?1 WHERE id = ?2", rusqlite::params![path_to_sql(p), id])?;
        Ok(())
    }

    #[cfg_attr(not(test), allow(dead_code))] // usado por el historial (fase 2)
    pub fn get(&self, id: i64) -> anyhow::Result<CaptureRow> {
        Ok(self.0.query_row(
            "SELECT id, path, thumb_path, created_at, width, height, monitor, app_id, window_title, note,
                    original_path, annotations, edited_at
             FROM captures WHERE id = ?1",
            [id],
            |r| {
                Ok(CaptureRow {
                    id: r.get(0)?,
                    path: PathBuf::from(r.get::<_, String>(1)?),
                    thumb_path: r.get::<_, Option<String>>(2)?.map(PathBuf::from),
                    created_at_ms: r.get(3)?,
                    width: r.get(4)?,
                    height: r.get(5)?,
                    monitor: r.get(6)?,
                    app_id: r.get(7)?,
                    window_title: r.get(8)?,
                    note: r.get(9)?,
                    original_path: PathBuf::from(r.get::<_, String>(10)?),
                    annotations: r.get(11)?,
                    edited_at_ms: r.get(12)?,
                })
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> NewCapture {
        NewCapture {
            path: "/c/a.png".into(),
            original_path: "/c/a.orig.png".into(),
            thumb_path: None,
            created_at_ms: 1_765_449_125_000,
            width: 640,
            height: 320,
            monitor: "DP-1".into(),
            annotations: "{\"version\":1,\"items\":[]}".into(),
        }
    }

    #[test]
    fn migrates_to_v1() {
        let db = Db::open_in_memory().unwrap();
        let v: i64 = db.0.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
    }

    #[test]
    fn reopen_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub/c.db");
        let db = Db::open(&p).unwrap();
        db.insert(&sample()).unwrap();
        drop(db);
        let db = Db::open(&p).unwrap();
        assert!(db.get(1).is_ok());
    }

    #[test]
    fn insert_get_and_thumb() {
        let db = Db::open_in_memory().unwrap();
        let id = db.insert(&sample()).unwrap();
        db.set_thumb(id, Path::new("/t/1.png")).unwrap();
        let row = db.get(id).unwrap();
        assert_eq!(row.path, PathBuf::from("/c/a.png"));
        assert_eq!(row.original_path, PathBuf::from("/c/a.orig.png"));
        assert_eq!(row.thumb_path, Some(PathBuf::from("/t/1.png")));
        assert_eq!((row.width, row.height, row.created_at_ms), (640, 320, 1_765_449_125_000));
        assert_eq!(row.monitor.as_deref(), Some("DP-1"));
        assert!(row.app_id.is_none() && row.edited_at_ms.is_none());
        assert_eq!(row.annotations.as_deref(), Some("{\"version\":1,\"items\":[]}"));
    }
}
