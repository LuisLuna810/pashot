//! Lógica del Historial sin GTK: agrupación por día, búsqueda y borrados con deshacer.
use chrono::{DateTime, Local, NaiveDate};

use crate::db::{CaptureRow, Db};

const WEEKDAYS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const MONTHS: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre",
    "diciembre",
];

/// "Hoy", "Ayer" o "martes 8 de diciembre" (con " de 2025" si no es el año actual).
pub fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    use chrono::Datelike;
    if day == today {
        return "Hoy".into();
    }
    if Some(day) == today.pred_opt() {
        return "Ayer".into();
    }
    let weekday = WEEKDAYS[day.weekday().num_days_from_monday() as usize];
    let month = MONTHS[day.month0() as usize];
    let mut label = format!("{weekday} {} de {month}", day.day());
    if day.year() != today.year() {
        label.push_str(&format!(" de {}", day.year()));
    }
    label
}

#[derive(Debug, Clone)]
pub struct DayGroup {
    pub day: NaiveDate,
    pub label: String,
    pub rows: Vec<CaptureRow>,
}

fn local_time(ms: i64) -> DateTime<Local> {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local)
}

/// Agrupa por día local conservando el orden de entrada.
pub fn group_by_day(rows: Vec<CaptureRow>, now: DateTime<Local>) -> Vec<DayGroup> {
    let today = now.date_naive();
    let mut groups: Vec<DayGroup> = Vec::new();
    for row in rows {
        let day = local_time(row.created_at_ms).date_naive();
        match groups.last_mut() {
            Some(g) if g.day == day => g.rows.push(row),
            _ => groups.push(DayGroup { day, label: day_label(day, today), rows: vec![row] }),
        }
    }
    groups
}

/// Minúsculas y sin tildes ni diéresis (para buscar).
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Cada palabra de la consulta debe aparecer en fichero, monitor, nota o fecha (dd/mm/aaaa).
pub fn matches_search(row: &CaptureRow, query: &str) -> bool {
    let haystack = normalize(&format!(
        "{} {} {} {}",
        row.path.file_name().map(|f| f.to_string_lossy()).unwrap_or_default(),
        row.monitor.as_deref().unwrap_or(""),
        row.note.as_deref().unwrap_or(""),
        local_time(row.created_at_ms).format("%d/%m/%Y"),
    ));
    normalize(query).split_whitespace().all(|word| haystack.contains(word))
}

/// Capturas borradas en la interfaz pero aún recuperables con "Deshacer".
#[derive(Default)]
pub struct PendingDeletes {
    rows: Vec<CaptureRow>,
}

impl PendingDeletes {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(&mut self, row: CaptureRow) {
        if !self.is_pending(row.id) {
            self.rows.push(row);
        }
    }

    pub fn undo(&mut self, id: i64) -> Option<CaptureRow> {
        let pos = self.rows.iter().position(|r| r.id == id)?;
        Some(self.rows.remove(pos))
    }

    pub fn is_pending(&self, id: i64) -> bool {
        self.rows.iter().any(|r| r.id == id)
    }

    /// Borra de verdad: fila y ficheros (los que ya no existan no son error).
    pub fn commit(&mut self, db: &Db, id: i64) -> anyhow::Result<()> {
        let Some(row) = self.undo(id) else { return Ok(()) };
        db.delete(row.id)?;
        for path in [Some(&row.path), Some(&row.original_path), row.thumb_path.as_ref()].into_iter().flatten() {
            if let Err(e) = std::fs::remove_file(path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("no se pudo borrar {}: {e}", path.display());
                }
            }
        }
        Ok(())
    }

    pub fn commit_all(&mut self, db: &Db) -> anyhow::Result<()> {
        let ids: Vec<i64> = self.rows.iter().map(|r| r.id).collect();
        for id in ids {
            self.commit(db, id)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::Document;
    use chrono::TimeZone;

    fn row(id: i64, ms: i64) -> CaptureRow {
        CaptureRow {
            id,
            path: format!("/c/2026-12-11_10-00-0{id}.png").into(),
            thumb_path: None,
            created_at_ms: ms,
            width: 10,
            height: 10,
            monitor: None,
            app_id: None,
            window_title: None,
            note: None,
            original_path: "/c/x.orig.png".into(),
            annotations: None,
            edited_at_ms: None,
        }
    }

    fn saved_row(db: &Db, dir: &std::path::Path) -> CaptureRow {
        let img = image::RgbaImage::new(8, 8);
        let s = crate::save::save_capture(db, dir, &dir.join("t"), &img, &Document::default(), "DP-1", Local::now(), &crate::TestFlattener).unwrap();
        db.get(s.id).unwrap()
    }

    #[test]
    fn labels() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(day_label(today, today), "Hoy");
        assert_eq!(day_label(today.pred_opt().unwrap(), today), "Ayer");
        assert_eq!(day_label(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(), today), "martes 8 de diciembre");
        assert_eq!(day_label(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(), today), "miércoles 1 de enero de 2025");
    }

    #[test]
    fn groups_split_at_local_midnight() {
        let at = |d, h, m| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp_millis();
        let rows = vec![row(3, at(11, 0, 0)), row(2, at(10, 23, 59)), row(1, at(10, 23, 59))];
        let g = group_by_day(rows, Local.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap());
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].label.as_str(), g[0].rows.len()), ("Hoy", 1));
        assert_eq!((g[1].label.as_str(), g[1].rows.len()), ("Ayer", 2));
        assert_eq!(g[1].rows[0].id, 2);
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let mut r = row(1, Local.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap().timestamp_millis());
        r.note = Some("Canción del Día".into());
        r.monitor = Some("DP-1".into());
        assert!(matches_search(&r, "cancion dia"));
        assert!(matches_search(&r, "dp-1"));
        assert!(matches_search(&r, "11/12/2026"));
        assert!(matches_search(&r, ""));
        assert!(!matches_search(&r, "hdmi"));
        assert_eq!(normalize("ÁÉÍÓÚ Üñ"), "aeiou un");
    }

    #[test]
    fn pending_delete_undo_and_commit() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let r = saved_row(&db, dir.path());
        let mut p = PendingDeletes::new();
        p.schedule(r.clone());
        assert!(p.is_pending(r.id));
        assert_eq!(p.undo(r.id).map(|x| x.id), Some(r.id));
        assert!(!p.is_pending(r.id));
        p.schedule(r.clone());
        p.commit(&db, r.id).unwrap();
        assert!(db.get(r.id).is_err());
        assert!(!r.path.exists() && !r.original_path.exists());
        assert!(!r.thumb_path.unwrap().exists());
    }

    #[test]
    fn commit_all_on_close() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let a = saved_row(&db, &dir.path().join("a"));
        let b = saved_row(&db, &dir.path().join("b"));
        let mut p = PendingDeletes::new();
        p.schedule(a.clone());
        p.schedule(b.clone());
        std::fs::remove_file(&b.path).unwrap();
        p.commit_all(&db).unwrap();
        assert!(db.get(a.id).is_err() && db.get(b.id).is_err());
        assert!(!p.is_pending(a.id));
    }
}
