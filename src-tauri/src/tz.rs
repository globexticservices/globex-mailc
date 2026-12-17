//! Zonas horarias y fechas de calendario.
//!
//! La interfaz envía la zona IANA del equipo (p. ej. «Europe/Madrid»). Graph la acepta tal cual;
//! EWS necesita el identificador de Windows («Romance Standard Time») en la cabecera TimeZoneContext.
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

const MAP: &[(&str, &str)] = &[
    ("Europe/Madrid", "Romance Standard Time"),
    ("Europe/Paris", "Romance Standard Time"),
    ("Europe/Brussels", "Romance Standard Time"),
    ("Europe/Copenhagen", "Romance Standard Time"),
    ("Africa/Ceuta", "Romance Standard Time"),
    ("Atlantic/Canary", "GMT Standard Time"),
    ("Europe/London", "GMT Standard Time"),
    ("Europe/Lisbon", "GMT Standard Time"),
    ("Europe/Dublin", "GMT Standard Time"),
    ("Atlantic/Madeira", "GMT Standard Time"),
    ("Europe/Berlin", "W. Europe Standard Time"),
    ("Europe/Amsterdam", "W. Europe Standard Time"),
    ("Europe/Rome", "W. Europe Standard Time"),
    ("Europe/Vienna", "W. Europe Standard Time"),
    ("Europe/Stockholm", "W. Europe Standard Time"),
    ("Europe/Oslo", "W. Europe Standard Time"),
    ("Europe/Zurich", "W. Europe Standard Time"),
    ("Europe/Luxembourg", "W. Europe Standard Time"),
    ("Europe/Andorra", "W. Europe Standard Time"),
    ("Europe/Monaco", "W. Europe Standard Time"),
    ("Europe/Malta", "W. Europe Standard Time"),
    ("Europe/Warsaw", "Central European Standard Time"),
    ("Europe/Zagreb", "Central European Standard Time"),
    ("Europe/Sarajevo", "Central European Standard Time"),
    ("Europe/Skopje", "Central European Standard Time"),
    ("Europe/Prague", "Central Europe Standard Time"),
    ("Europe/Budapest", "Central Europe Standard Time"),
    ("Europe/Belgrade", "Central Europe Standard Time"),
    ("Europe/Bratislava", "Central Europe Standard Time"),
    ("Europe/Ljubljana", "Central Europe Standard Time"),
    ("Europe/Athens", "GTB Standard Time"),
    ("Europe/Bucharest", "GTB Standard Time"),
    ("Europe/Helsinki", "FLE Standard Time"),
    ("Europe/Kiev", "FLE Standard Time"),
    ("Europe/Kyiv", "FLE Standard Time"),
    ("Europe/Riga", "FLE Standard Time"),
    ("Europe/Sofia", "FLE Standard Time"),
    ("Europe/Tallinn", "FLE Standard Time"),
    ("Europe/Vilnius", "FLE Standard Time"),
    ("Europe/Istanbul", "Turkey Standard Time"),
    ("Europe/Moscow", "Russian Standard Time"),
    ("Africa/Casablanca", "Morocco Standard Time"),
    ("Africa/Lagos", "W. Central Africa Standard Time"),
    ("Africa/Algiers", "W. Central Africa Standard Time"),
    ("Africa/Cairo", "Egypt Standard Time"),
    ("Africa/Johannesburg", "South Africa Standard Time"),
    ("Asia/Dubai", "Arabian Standard Time"),
    ("Asia/Kolkata", "India Standard Time"),
    ("Asia/Calcutta", "India Standard Time"),
    ("Asia/Shanghai", "China Standard Time"),
    ("Asia/Hong_Kong", "China Standard Time"),
    ("Asia/Tokyo", "Tokyo Standard Time"),
    ("Asia/Singapore", "Singapore Standard Time"),
    ("Australia/Sydney", "AUS Eastern Standard Time"),
    ("America/New_York", "Eastern Standard Time"),
    ("America/Toronto", "Eastern Standard Time"),
    ("America/Chicago", "Central Standard Time"),
    ("America/Denver", "Mountain Standard Time"),
    ("America/Phoenix", "US Mountain Standard Time"),
    ("America/Los_Angeles", "Pacific Standard Time"),
    ("America/Anchorage", "Alaskan Standard Time"),
    ("Pacific/Honolulu", "Hawaiian Standard Time"),
    ("America/Halifax", "Atlantic Standard Time"),
    ("America/Mexico_City", "Central Standard Time (Mexico)"),
    ("America/Monterrey", "Central Standard Time (Mexico)"),
    ("America/Bogota", "SA Pacific Standard Time"),
    ("America/Lima", "SA Pacific Standard Time"),
    ("America/Guayaquil", "SA Pacific Standard Time"),
    ("America/Panama", "SA Pacific Standard Time"),
    ("America/Caracas", "Venezuela Standard Time"),
    ("America/Santiago", "Pacific SA Standard Time"),
    ("America/Buenos_Aires", "Argentina Standard Time"),
    ("America/Argentina/Buenos_Aires", "Argentina Standard Time"),
    ("America/Sao_Paulo", "E. South America Standard Time"),
    ("America/Montevideo", "Montevideo Standard Time"),
    ("America/Asuncion", "Paraguay Standard Time"),
    ("America/La_Paz", "SA Western Standard Time"),
    ("America/Santo_Domingo", "SA Western Standard Time"),
    ("America/Puerto_Rico", "SA Western Standard Time"),
    ("America/Guatemala", "Central America Standard Time"),
    ("America/Costa_Rica", "Central America Standard Time"),
    ("America/El_Salvador", "Central America Standard Time"),
    ("America/Tegucigalpa", "Central America Standard Time"),
    ("America/Managua", "Central America Standard Time"),
    ("America/Havana", "Cuba Standard Time"),
    ("UTC", "UTC"),
    ("Etc/UTC", "UTC"),
    ("Etc/GMT", "UTC"),
];

/// Identificador de zona horaria de Windows para una zona IANA.
pub fn windows_tz(iana: &str) -> Option<&'static str> {
    MAP.iter().find(|(i, _)| i.eq_ignore_ascii_case(iana)).map(|(_, w)| *w)
}

/// Medianoche local (en segundos UTC) de una fecha.
pub fn local_midnight(d: NaiveDate) -> i64 {
    let ndt = d.and_hms_opt(0, 0, 0).unwrap_or_default();
    Local.from_local_datetime(&ndt).earliest().map(|t| t.timestamp()).unwrap_or_else(|| ndt.and_utc().timestamp())
}

/// Fecha local más próxima a un instante (redondea a medianoche).
/// Sirve para eventos de día completo y fechas de vencimiento que el servidor devuelve en UTC.
pub fn nearest_local_date(ts: i64) -> NaiveDate {
    let dt = Local.timestamp_opt(ts, 0).single().unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    let d = dt.date_naive();
    if dt.hour() >= 12 { d.succ_opt().unwrap_or(d) } else { d }
}

/// Fecha de un valor «solo fecha» (cumpleaños, vencimiento) guardado como instante UTC.
/// Los servidores lo guardan como medianoche local, medianoche UTC o mediodía UTC:
/// se toma el día local salvo que sea ya de noche (medianoche UTC vista desde América).
pub fn date_only(ts: i64) -> NaiveDate {
    let dt = Local.timestamp_opt(ts, 0).single().unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    let d = dt.date_naive();
    if dt.hour() >= 18 { d.succ_opt().unwrap_or(d) } else { d }
}

/// Normaliza un instante de día completo a la medianoche local más próxima.
pub fn all_day(ts: i64) -> i64 {
    local_midnight(nearest_local_date(ts))
}

/// Analiza "2026-12-15T08:00:00.0000000" (sin zona) como UTC.
pub fn naive_utc(s: &str) -> Option<i64> {
    let s = s.trim().trim_end_matches('Z');
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .ok()
        .map(|d| Utc.from_utc_datetime(&d).timestamp())
}

/// "YYYY-MM-DD" de la parte de fecha de un valor sin zona.
pub fn date_part(s: &str) -> String {
    s.get(..10).filter(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()).unwrap_or("").to_string()
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_and_parsing() {
        assert_eq!(windows_tz("Europe/Madrid"), Some("Romance Standard Time"));
        assert_eq!(windows_tz("europe/madrid"), Some("Romance Standard Time"));
        assert_eq!(windows_tz("Mars/Olympus"), None);
        assert_eq!(naive_utc("1970-01-01T00:01:00.0000000"), Some(60));
        assert_eq!(naive_utc("1970-01-01T00:01:00"), Some(60));
        assert_eq!(date_part("2026-12-15T00:00:00.0000000"), "2026-12-15");
        assert_eq!(date_part("basura"), "");
        // Un instante a ±11 h de la medianoche local se redondea a ese día
        let d = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let m = local_midnight(d);
        assert_eq!(nearest_local_date(m - 3600 * 11), d);
        assert_eq!(nearest_local_date(m + 3600 * 11), d);
        assert_eq!(all_day(m + 3600), m);
        // Solo fecha: medianoche local, mediodía UTC del mismo día y medianoche UTC dan el mismo día
        assert_eq!(date_only(m), d);
        assert_eq!(date_only(d.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp()), d);
        assert_eq!(date_only(m + 3600 * 13), d);
    }
}
