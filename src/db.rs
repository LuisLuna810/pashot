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

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DateFilter {
    #[default]
    All,
    Today,
    Yesterday,
    Last7,
    Last30,
}

impl DateFilter {
    /// Intervalo `[desde, hasta)` en ms de época según días naturales locales; `All` → `None`.
    pub fn range_ms(self, now: chrono::DateTime<chrono::Local>) -> Option<(i64, i64)> {
        let today = now.date_naive();
        let start_of = |days_ago: i64| local_midnight_ms(today - chrono::Days::new(days_ago as u64));
        let tomorrow = local_midnight_ms(today + chrono::Days::new(1));
        match self {
            DateFilter::All => None,
            DateFilter::Today => Some((start_of(0), tomorrow)),
            DateFilter::Yesterday => Some((start_of(1), start_of(0))),
            DateFilter::Last7 => Some((start_of(6), tomorrow)),
            DateFilter::Last30 => Some((start_of(29), tomorrow)),
        }
    }
}

/// Medianoche local de un día, en ms de época (si la medianoche no existe por cambio de hora,
/// la primera hora válida del día).
fn local_midnight_ms(day: chrono::NaiveDate) -> i64 {
    use chrono::TimeZone;
    let midnight = day.and_hms_opt(0, 0, 0).expect("medianoche válida");
    chrono::Local
        .from_local_datetime(&midnight)
        .earliest()
        .or_else(|| chrono::Local.from_local_datetime(&(midnight + chrono::Duration::hours(1))).earliest())
        .map(|t| t.timestamp_millis())
        .unwrap_or_else(|| midnight.and_utc().timestamp_millis())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryFilter {
    pub date: DateFilter,
    pub monitor: Option<String>,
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

    /// Capturas que cumplen el filtro, de la más reciente a la más antigua.
    pub fn list(&self, f: &HistoryFilter, now: chrono::DateTime<chrono::Local>) -> anyhow::Result<Vec<CaptureRow>> {
        let (from, to) = match f.date.range_ms(now) {
            Some((a, b)) => (Some(a), Some(b)),
            None => (None, None),
        };
        let mut stmt = self.0.prepare(&format!(
            "SELECT {COLUMNS} FROM captures
             WHERE (?1 IS NULL OR created_at >= ?1) AND (?2 IS NULL OR created_at < ?2) AND (?3 IS NULL OR monitor = ?3)
             ORDER BY created_at DESC, id DESC"
        ))?;
        let rows = stmt.query_map(rusqlite::params![from, to, f.monitor], map_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn recent(&self, limit: usize) -> anyhow::Result<Vec<CaptureRow>> {
        let mut stmt = self.0.prepare(&format!("SELECT {COLUMNS} FROM captures ORDER BY created_at DESC, id DESC LIMIT ?1"))?;
        let rows = stmt.query_map([limit as i64], map_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Conectores de monitor presentes en el historial, ordenados.
    pub fn monitors(&self) -> anyhow::Result<Vec<String>> {
        let mut stmt = self.0.prepare("SELECT DISTINCT monitor FROM captures WHERE monitor IS NOT NULL ORDER BY monitor")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn update_after_edit(&self, id: i64, annotations: &str, edited_at_ms: i64) -> anyhow::Result<()> {
        let changed = self.0.execute(
            "UPDATE captures SET annotations = ?1, edited_at = ?2 WHERE id = ?3",
            rusqlite::params![annotations, edited_at_ms, id],
        )?;
        anyhow::ensure!(changed == 1, "la captura {id} ya no está en el historial");
        Ok(())
    }

    /// Borra la fila (los ficheros los borra quien llama).
    pub fn delete(&self, id: i64) -> anyhow::Result<()> {
        self.0.execute("DELETE FROM captures WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> anyhow::Result<CaptureRow> {
        Ok(self.0.query_row(&format!("SELECT {COLUMNS} FROM captures WHERE id = ?1"), [id], map_row)?)
    }
}

const COLUMNS: &str = "id, path, thumb_path, created_at, width, height, monitor, app_id, window_title, note, \
                       original_path, annotations, edited_at";

fn map_row(r: &rusqlite::Row) -> rusqlite::Result<CaptureRow> {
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

    use chrono::TimeZone;

    fn noon(y: i32, m: u32, d: u32) -> chrono::DateTime<chrono::Local> {
        chrono::Local.with_ymd_and_hms(y, m, d, 12, 0, 0).unwrap()
    }

    fn insert_at(db: &Db, ms: i64, monitor: &str) -> i64 {
        db.insert(&NewCapture { created_at_ms: ms, monitor: monitor.into(), ..sample() }).unwrap()
    }

    #[test]
    fn date_ranges() {
        let now = noon(2026, 12, 11);
        let day = |d: u32| chrono::Local.with_ymd_and_hms(2026, 12, d, 0, 0, 0).unwrap().timestamp_millis();
        assert_eq!(DateFilter::All.range_ms(now), None);
        assert_eq!(DateFilter::Today.range_ms(now), Some((day(11), day(12))));
        assert_eq!(DateFilter::Yesterday.range_ms(now), Some((day(10), day(11))));
        assert_eq!(DateFilter::Last7.range_ms(now), Some((day(5), day(12))));
        let nov12 = chrono::Local.with_ymd_and_hms(2026, 11, 12, 0, 0, 0).unwrap().timestamp_millis();
        assert_eq!(DateFilter::Last30.range_ms(now), Some((nov12, day(12))));
    }

    #[test]
    fn list_filters_and_orders() {
        let db = Db::open_in_memory().unwrap();
        let now = noon(2026, 12, 11);
        let a = insert_at(&db, noon(2026, 12, 11).timestamp_millis(), "DP-1");
        let b = insert_at(&db, noon(2026, 12, 10).timestamp_millis(), "HDMI-1");
        let c = insert_at(&db, noon(2026, 11, 1).timestamp_millis(), "DP-1");
        let ids = |f: HistoryFilter| db.list(&f, now).unwrap().iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(HistoryFilter::default()), vec![a, b, c]);
        assert_eq!(ids(HistoryFilter { date: DateFilter::Today, monitor: None }), vec![a]);
        assert_eq!(ids(HistoryFilter { date: DateFilter::All, monitor: Some("DP-1".into()) }), vec![a, c]);
        assert_eq!(db.monitors().unwrap(), vec!["DP-1".to_string(), "HDMI-1".to_string()]);
        assert_eq!(db.recent(2).unwrap().iter().map(|r| r.id).collect::<Vec<_>>(), vec![a, b]);
    }

    #[test]
    fn list_includes_rows_with_missing_files() {
        let db = Db::open_in_memory().unwrap();
        insert_at(&db, 1, "DP-1");
        assert_eq!(db.list(&HistoryFilter::default(), noon(2026, 12, 11)).unwrap().len(), 1);
    }

    #[test]
    fn update_missing_row_is_error() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.update_after_edit(42, "{}", 1).is_err());
    }

    #[test]
    fn update_and_delete() {
        let db = Db::open_in_memory().unwrap();
        let id = insert_at(&db, 1, "DP-1");
        db.update_after_edit(id, "{\"version\":1,\"items\":[]}", 99).unwrap();
        assert_eq!(db.get(id).unwrap().edited_at_ms, Some(99));
        db.delete(id).unwrap();
        assert!(db.get(id).is_err());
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
