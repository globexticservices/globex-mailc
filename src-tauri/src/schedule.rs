//! Autoagendar: huecos libres del calendario para proponer fechas a un cliente.
//!
//! Los huecos se calculan en el equipo con el calendario guardado en la caché, y solo dentro del
//! horario configurado (días, franjas, duración, antelación y margen entre citas). Al modelo de
//! IA nunca se le envía el calendario: redacta la respuesta con una marca donde se ponen después
//! las fechas reales, en el momento de revisarla.
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use crate::state::{AccountRuntime, AppState};

type Res<T> = Result<T, String>;
type St<'a> = tauri::State<'a, std::sync::Arc<AppState>>;

/// Marca que el modelo deja en la respuesta donde va la lista de fechas.
pub const MARK: &str = "[HUECOS]";

const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Range {
    /// "HH:MM"
    pub from: String,
    pub to: String,
}

/// Horario de las citas que se proponen (Configuración → Autoagendar).
#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ScheduleConfig {
    /// Cuenta cuyo calendario se consulta (vacía: la primera cuenta principal)
    pub account: String,
    /// Días de la semana: 1 lunes … 7 domingo
    pub days: Vec<u32>,
    pub ranges: Vec<Range>,
    /// Duración de cada cita, en minutos
    pub minutes: u32,
    /// Fechas que se proponen
    pub count: u32,
    /// Antelación mínima, en horas
    pub notice_hours: u32,
    /// Hasta cuántos días por delante
    pub horizon_days: u32,
    /// Margen libre antes y después de cada cita del calendario, en minutos
    pub gap: u32,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        ScheduleConfig {
            account: String::new(),
            days: vec![1, 2, 3, 4, 5],
            ranges: vec![Range { from: "09:00".into(), to: "14:00".into() }, Range { from: "16:00".into(), to: "18:00".into() }],
            minutes: 60,
            count: 3,
            notice_hours: 24,
            horizon_days: 14,
            gap: 15,
        }
    }
}

/// Preferencias del cliente sacadas de su correo («la semana que viene», «por las tardes»…).
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SlotFilter {
    /// "YYYY-MM-DD": no antes de este día
    pub after: String,
    /// "YYYY-MM-DD": no después de este día
    pub before: String,
    /// "manana", "tarde" o vacío
    pub part: String,
    /// Duración pedida (0: la configurada)
    pub minutes: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Slot {
    pub start: i64,
    pub end: i64,
    /// «martes 22 de diciembre, de 10:00 a 11:00»
    pub label: String,
}

fn hm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

fn local_ts(d: NaiveDate, t: NaiveTime) -> Option<i64> {
    Local.from_local_datetime(&d.and_time(t)).earliest().map(|x| x.timestamp())
}

pub fn label(start: i64, end: i64) -> String {
    let (Some(s), Some(e)) = (Local.timestamp_opt(start, 0).single(), Local.timestamp_opt(end, 0).single()) else {
        return String::new();
    };
    format!(
        "{} {} de {}, de {}:{:02} a {}:{:02}",
        DIAS[s.weekday().num_days_from_monday() as usize],
        s.day(),
        MESES[s.month0() as usize],
        s.hour(),
        s.minute(),
        e.hour(),
        e.minute()
    )
}

/// Lista de fechas para el texto del correo.
pub fn list_text(slots: &[Slot]) -> String {
    slots.iter().map(|s| format!("• {}", s.label)).collect::<Vec<_>>().join("\n")
}

/// Huecos libres. `busy`: intervalos ocupados [inicio, fin) en segundos UTC. `now`: segundos UTC.
/// Devuelve hasta `max` huecos, repartidos: primero uno por día y, si faltan, más en los mismos días.
pub fn free_slots(cfg: &ScheduleConfig, filter: &SlotFilter, busy: &[(i64, i64)], now: i64, max: usize) -> Vec<Slot> {
    let minutes = if filter.minutes >= 15 && filter.minutes <= 8 * 60 { filter.minutes } else { cfg.minutes.clamp(15, 8 * 60) } as i64;
    let gap = cfg.gap.min(240) as i64 * 60;
    let step = 30 * 60;
    let earliest = now + cfg.notice_hours.min(24 * 60) as i64 * 3600;
    let today = Local.timestamp_opt(now, 0).single().map(|d| d.date_naive()).unwrap_or_default();
    let after = NaiveDate::parse_from_str(&filter.after, "%Y-%m-%d").ok();
    let before = NaiveDate::parse_from_str(&filter.before, "%Y-%m-%d").ok();
    let horizon = cfg.horizon_days.clamp(1, 120) as i64;
    let free = |s: i64, e: i64| !busy.iter().any(|&(bs, be)| bs < e + gap && be > s - gap);

    // Por día, todos los huecos posibles en orden
    let mut days: Vec<Vec<Slot>> = vec![];
    // El cliente puede pedir fechas más allá del horizonte («el mes que viene»): hasta 90 días
    let mut last_day = today + Duration::days(horizon);
    if let Some(a) = after.filter(|a| *a > today) {
        last_day = last_day.max(a + Duration::days(horizon.min(14)));
    }
    if let Some(b) = before {
        last_day = last_day.max(b);
    }
    last_day = last_day.min(today + Duration::days(90));
    let mut d = after.filter(|a| *a > today).unwrap_or(today);
    while d <= last_day {
        if !cfg.days.contains(&(d.weekday().number_from_monday())) || before.is_some_and(|b| d > b) {
            d += Duration::days(1);
            continue;
        }
        let mut list = vec![];
        for r in &cfg.ranges {
            let (Some(rf), Some(rt)) = (hm(&r.from), hm(&r.to)) else { continue };
            let (Some(rs), Some(re)) = (local_ts(d, rf), local_ts(d, rt)) else { continue };
            let mut t = rs;
            while t + minutes * 60 <= re {
                let hour = Local.timestamp_opt(t, 0).single().map(|x| x.hour()).unwrap_or(0);
                let part_ok = match filter.part.as_str() {
                    "manana" => hour < 14,
                    "tarde" => hour >= 14,
                    _ => true,
                };
                let e = t + minutes * 60;
                if t >= earliest && part_ok && free(t, e) {
                    list.push(Slot { start: t, end: e, label: label(t, e) });
                }
                t += step;
            }
        }
        list.sort_by_key(|s| s.start);
        if !list.is_empty() {
            days.push(list);
        }
        d += Duration::days(1);
    }
    // Reparto: el primero de cada día; luego, en cada día, otro al menos 2 horas después del anterior
    let mut out: Vec<Slot> = vec![];
    let mut taken: Vec<Vec<i64>> = vec![vec![]; days.len()];
    for _round in 0..4 {
        for (i, list) in days.iter().enumerate() {
            if out.len() >= max {
                break;
            }
            if let Some(s) = list.iter().find(|s| taken[i].iter().all(|&t| (s.start - t).abs() >= 2 * 3600)) {
                taken[i].push(s.start);
                out.push(s.clone());
            }
        }
    }
    out.sort_by_key(|s| s.start);
    out
}

/// Cuenta cuyo calendario se consulta.
fn calendar_account(state: &AppState, cfg: &ScheduleConfig) -> Option<std::sync::Arc<AccountRuntime>> {
    let all = state.all();
    all.iter().find(|a| !cfg.account.is_empty() && a.id == cfg.account).cloned().or_else(|| all.iter().find(|a| a.cfg().owner.is_empty()).cloned()).or_else(|| all.first().cloned())
}

/// Intervalos ocupados del calendario principal de la cuenta (lo que no está como «libre»).
fn busy_intervals(rt: &AccountRuntime, from: i64, to: i64) -> Vec<(i64, i64)> {
    let folders: Vec<_> = rt.cache.pim_folders().unwrap_or_default().into_iter().filter(|f| f.kind == "calendar").collect();
    let mut cals: Vec<String> = folders.iter().filter(|f| f.is_default).map(|f| f.id.clone()).collect();
    if cals.is_empty() {
        cals = folders.iter().map(|f| f.id.clone()).collect();
    }
    rt.cache
        .events(&cals, from, to)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.is_cancelled && e.my_response != "declined" && e.show_as != "free")
        .map(|e| (e.start, e.end.max(e.start + 60)))
        .collect()
}

/// Huecos libres para proponer, con las preferencias del cliente.
pub fn slots_for(state: &AppState, cfg: &ScheduleConfig, filter: &SlotFilter, max: usize) -> Vec<Slot> {
    let Some(rt) = calendar_account(state, cfg) else { return vec![] };
    let now = chrono::Utc::now().timestamp();
    let to = now + 92 * 86_400;
    let busy = busy_intervals(&rt, now - 86_400, to);
    free_slots(cfg, filter, &busy, now, max)
}

/// Huecos libres (para «Proponer fechas» al escribir un correo).
#[tauri::command]
pub fn schedule_slots(state: St, cfg: ScheduleConfig, filter: Option<SlotFilter>, max: Option<usize>) -> Res<Vec<Slot>> {
    Ok(slots_for(&state, &cfg, &filter.unwrap_or_default(), max.unwrap_or(cfg.count as usize + 4).clamp(1, 30)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(y: i32, m: u32, d: u32, h: u32, mi: u32) -> i64 {
        local_ts(NaiveDate::from_ymd_opt(y, m, d).unwrap(), NaiveTime::from_hms_opt(h, mi, 0).unwrap()).unwrap()
    }

    #[test]
    fn slots_respect_hours_busy_and_preferences() {
        // Lunes 14 de diciembre de 2026, 8:00
        let now = ts(2026, 12, 14, 8, 0);
        let cfg = ScheduleConfig { count: 3, notice_hours: 24, horizon_days: 7, gap: 15, ..Default::default() };
        // Martes ocupado de 9 a 12:30
        let busy = vec![(ts(2026, 12, 15, 9, 0), ts(2026, 12, 15, 12, 30))];
        let s = free_slots(&cfg, &SlotFilter::default(), &busy, now, 3);
        assert_eq!(s.len(), 3);
        // Antelación de 24 h y margen de 15 min tras la cita: el martes, a las 13:00
        assert_eq!(s[0].start, ts(2026, 12, 15, 13, 0));
        assert_eq!(s[0].end - s[0].start, 3600);
        assert!(s[0].label.starts_with("martes 15 de diciembre, de 13:00 a 14:00"), "{}", s[0].label);
        // Uno por día, y nunca en fin de semana ni fuera de las franjas
        assert_eq!(s[1].start, ts(2026, 12, 16, 9, 0));
        assert_eq!(s[2].start, ts(2026, 12, 17, 9, 0));
        // Por las tardes, a partir del jueves
        let f = SlotFilter { after: "2026-12-17".into(), part: "tarde".into(), ..Default::default() };
        let s = free_slots(&cfg, &f, &busy, now, 3);
        assert_eq!(s[0].start, ts(2026, 12, 17, 16, 0));
        assert_eq!(s[1].start, ts(2026, 12, 18, 16, 0));
        // Viernes 18 y lunes 21 (el fin de semana no): tercero, el lunes
        assert_eq!(s[2].start, ts(2026, 12, 21, 16, 0));
        assert!(list_text(&s).starts_with("• jueves 17 de diciembre, de 16:00 a 17:00"));
    }
}
