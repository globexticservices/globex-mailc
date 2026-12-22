//! Pruebas de la caché SQLite, el índice Tantivy y las utilidades HTML.
use crate::cache::Cache;
use crate::html;
use crate::index::SearchIndex;
use crate::models::{Address, AttachmentInfo, Folder, FullMessage};

fn tmpdir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mailc-test-{name}-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn msg(id: &str, folder: &str, subject: &str, from: &str, body: &str, received: i64) -> FullMessage {
    FullMessage {
        id: id.into(),
        changekey: "ck1".into(),
        folder_id: folder.into(),
        subject: subject.into(),
        sender: Address { name: from.into(), email: format!("{}@globex.es", from.to_lowercase().replace(' ', ".")) },
        to: vec![Address { name: "Pedro".into(), email: "pedro@globex.es".into() }],
        cc: vec![],
        received,
        is_read: false,
        flagged: false,
        has_attachments: true,
        importance: "normal".into(),
        body_html: body.into(),
        size: 100,
        attachments: vec![AttachmentInfo { id: "a1".into(), name: "Presupuesto_2027.xlsx".into(), ..Default::default() }],
        meeting: false,
        verb: 0,
        verb_time: 0,
    }
}

#[test]
fn html_to_text_and_preview() {
    let t = html::to_text("<html><head><style>p{color:red}</style></head><body><p>Hola&nbsp;Ana,</p><p>Revisión &amp; cierre</p><script>x()</script></body></html>");
    assert!(t.contains("Hola Ana,"));
    assert!(t.contains("Revisión & cierre"));
    assert!(!t.contains("color:red"));
    assert!(!t.contains("x()"));
    assert_eq!(html::preview("  a\n\n b  "), "a b");
}

#[test]
fn cache_sorting() {
    let dir = tmpdir("sort");
    let c = Cache::open(&dir.join("c.sqlite")).unwrap();
    c.replace_folders(&[Folder { id: "in".into(), parent_id: None, name: "Bandeja".into(), kind: "inbox".into(), unread: 0, total: 0 }]).unwrap();
    let mut a = msg("a", "in", "RE: Presupuesto", "Zoe", "", 3);
    a.size = 500;
    let mut b = msg("b", "in", "Agenda", "ana", "", 2);
    b.size = 9000;
    b.importance = "high".into();
    let mut d = msg("d", "in", "Factura", "Luis", "", 1);
    d.is_read = true;
    c.insert_messages(&[(a, String::new()), (b, String::new()), (d, String::new())]).unwrap();
    let ids = |s: &str, dir: &str| c.list("in", "all", s, dir, 0, 10).unwrap().iter().map(|m| m.id.clone()).collect::<Vec<_>>().join("");
    assert_eq!(ids("date", "desc"), "abd");
    assert_eq!(ids("date", "asc"), "dba");
    assert_eq!(ids("from", "asc"), "bda"); // ana, Luis, Zoe (sin distinguir mayúsculas)
    assert_eq!(ids("subject", "asc"), "bda"); // Agenda, Factura, (RE:) Presupuesto
    assert_eq!(ids("size", "desc"), "bad");
    assert_eq!(ids("importance", "desc"), "bad");
    assert_eq!(ids("unread", "desc"), "abd");
    let first = &c.list("in", "all", "date", "desc", 0, 1).unwrap()[0];
    assert_eq!((first.size, first.to.as_str()), (500, "Pedro"));
    assert_eq!(crate::cache::subject_key("RE: Fwd: RV:  Hola"), "hola");
    // Panel «Hoy»: mensajes de un intervalo, excluyendo tipos de carpeta
    let today = c.between(2, 10, &["sent", "deleted"]).unwrap();
    assert_eq!(today.iter().map(|m| m.id.as_str()).collect::<String>(), "ab");
    assert_eq!(today[0].to, "Pedro");
    assert!(c.between(0, 10, &["inbox"]).unwrap().is_empty());
    // Respondido / reenviado: marca local al enviar, y cambio detectado al sincronizar
    assert_eq!(c.set_verb("b", 102, 50).unwrap().as_deref(), Some("in"));
    assert_eq!(c.set_verb("noexiste", 102, 50).unwrap(), None);
    let b = c.list("in", "all", "date", "desc", 0, 10).unwrap().into_iter().find(|m| m.id == "b").unwrap();
    assert_eq!(b.verb, 102);
    assert_eq!((c.get("b").unwrap().unwrap().verb, c.get("b").unwrap().unwrap().verb_time), (102, 50));
    assert_eq!(c.local_states("in", None).unwrap()["b"].verb, 102);
    let st = crate::models::ItemState { id: "d".into(), changekey: "ck2".into(), is_read: true, flagged: false, received: 1, verb: 104, verb_time: 60 };
    c.update_states(&[&st]).unwrap();
    assert_eq!(c.get("d").unwrap().unwrap().verb, 104);
    // Un servidor que no informa del respondido (0) no borra el que ya se conocía
    let st = crate::models::ItemState { changekey: "ck3".into(), verb: 0, verb_time: 0, ..st };
    c.update_states(&[&st]).unwrap();
    assert_eq!(c.get("d").unwrap().unwrap().verb, 104);
    // Revisión rápida: solo lo recibido desde una fecha
    let mut recent: Vec<String> = c.local_states("in", Some(2)).unwrap().into_keys().collect();
    recent.sort();
    assert_eq!(recent, ["a", "b"]);
    // Contadores de la caché (a y b sin leer) y lo que la ventana de caché va a quitar
    assert_eq!(c.local_counts("in"), (3, 2));
    assert_eq!(c.counts_older_than(3).get("in"), Some(&(2, 1)));
    assert!(c.counts_older_than(1).is_empty());
    // Datos de control
    assert_eq!(c.meta_get("listed:in"), None);
    c.meta_set("listed:in", "1,2,3").unwrap();
    assert_eq!(c.meta_get("listed:in").as_deref(), Some("1,2,3"));
    assert_eq!(c.unverbed_ids("in", 10).unwrap(), ["a"]);
    drop(c);
    // Una caché creada antes de esta versión (sin las columnas nuevas) se actualiza al abrirla
    let old = dir.join("old.sqlite");
    {
        let x = rusqlite::Connection::open(&old).unwrap();
        x.execute_batch("CREATE TABLE messages(id TEXT PRIMARY KEY, folder_id TEXT NOT NULL, changekey TEXT NOT NULL DEFAULT '', subject TEXT NOT NULL DEFAULT '', sender_name TEXT NOT NULL DEFAULT '', sender_email TEXT NOT NULL DEFAULT '', to_json TEXT NOT NULL DEFAULT '[]', cc_json TEXT NOT NULL DEFAULT '[]', received INTEGER NOT NULL, is_read INTEGER NOT NULL, flagged INTEGER NOT NULL, has_attachments INTEGER NOT NULL, importance TEXT NOT NULL DEFAULT 'normal', preview TEXT NOT NULL DEFAULT '', body_html TEXT, size INTEGER NOT NULL DEFAULT 0, meeting INTEGER NOT NULL DEFAULT 0);
          INSERT INTO messages(id,folder_id,received,is_read,flagged,has_attachments) VALUES('v','in',5,1,0,0);").unwrap();
    }
    let c = Cache::open(&old).unwrap();
    assert_eq!(c.get("v").unwrap().unwrap().verb, 0);
    drop(c);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn inline_cid_replacement() {
    let out = html::inline_cids(r#"<img src="cid:logo@01">"#, &[("<logo@01>".into(), "image/png".into(), vec![1, 2, 3])]);
    assert_eq!(out, r#"<img src="data:image/png;base64,AQID">"#);
}

#[test]
fn cache_roundtrip_window_and_counts() {
    let dir = tmpdir("cache");
    let c = Cache::open(&dir.join("c.sqlite")).unwrap();
    c.replace_folders(&[Folder { id: "in".into(), parent_id: None, name: "Bandeja de entrada".into(), kind: "inbox".into(), unread: 2, total: 2 }])
        .unwrap();
    let m1 = msg("1", "in", "Reunión", "Luis Martín", "<p>uno</p>", 2_000_000_000);
    let m2 = msg("2", "in", "Antiguo", "Marta", "<p>dos</p>", 1_000_000_000);
    c.insert_messages(&[(m1, "uno".into()), (m2, "dos".into())]).unwrap();
    assert_eq!(c.count("in", "all").unwrap(), 2);
    assert_eq!(c.list("in", "all", "date", "desc", 0, 10).unwrap()[0].id, "1"); // más reciente primero
    let d = c.set_read(&["1".into()], true).unwrap();
    assert_eq!(d.get("in"), Some(&-1));
    assert_eq!(c.folders().unwrap()[0].unread, 1);
    assert_eq!(c.count("in", "unread").unwrap(), 1);
    let removed = c.purge_older_than(1_500_000_000).unwrap();
    assert_eq!(removed, vec!["2".to_string()]);
    let full = c.get("1").unwrap().unwrap();
    assert_eq!(full.attachments.len(), 1);
    assert_eq!(full.to[0].email, "pedro@globex.es");
    c.remove_with_counts(&["1".into()]).unwrap();
    assert_eq!(c.folders().unwrap()[0].total, 1);
    drop(c);
    let _ = std::fs::remove_dir_all(dir);
}

/// Crea un perfil de demostración (solo caché, servidor inexistente) en MAILC_SEED_DIR.
/// Uso: MAILC_SEED_DIR=... cargo test seed_demo_profile -- --ignored
#[test]
#[ignore]
fn seed_demo_profile() {
    use crate::accounts::{AccountConfig, Store};
    let dir = std::path::PathBuf::from(std::env::var("MAILC_SEED_DIR").expect("MAILC_SEED_DIR"));
    let store = Store::new(dir).unwrap();
    let cfg = AccountConfig {
        id: "demo".into(),
        kind: "ews".into(),
        email: "pedro@globex.es".into(),
        display_name: "Pedro (Globex)".into(),
        username: "GLOBEX\\pedro".into(),
        server: "exchange.globex.invalid".into(),
        ews_url: String::new(),
        auth_type: "NTLM".into(),
        verify_ssl: true,
        client_id: String::new(),
        tenant: "organizations".into(),
        cache_months: 12,
        owner: String::new(),
        owner_email: String::new(),
        in_host: String::new(), in_port: 0, in_security: String::new(), smtp_host: String::new(), smtp_port: 0, smtp_security: String::new(),
    };
    store.save_accounts(&[cfg.clone()]).unwrap();
    store.set_secret("demo", "password", "demo").unwrap();
    let adir = store.account_dir("demo");
    std::fs::create_dir_all(&adir).unwrap();
    let cache = Cache::open(&adir.join("cache.sqlite")).unwrap();
    let ix = SearchIndex::open(&adir.join("index")).unwrap();
    let f = |id: &str, name: &str, kind: &str, parent: Option<&str>, unread, total| Folder {
        id: id.into(), parent_id: parent.map(Into::into), name: name.into(), kind: kind.into(), unread, total,
    };
    cache
        .replace_folders(&[
            f("in", "Bandeja de entrada", "inbox", None, 3, 1250),
            f("dr", "Borradores", "drafts", None, 0, 2),
            f("se", "Elementos enviados", "sent", None, 0, 830),
            f("de", "Elementos eliminados", "deleted", None, 0, 41),
            f("ju", "Correo no deseado", "junk", None, 1, 6),
            f("ar", "Archivo", "archive", None, 0, 3120),
            f("pr", "Proyectos", "folder", None, 2, 64),
            f("ac", "Cliente ACME", "folder", Some("pr"), 2, 22),
        ])
        .unwrap();
    let now = chrono::Utc::now().timestamp();
    let data = [
        ("Luis Martín", "Revisión del presupuesto Q1", 0.3, false, true, false, "high"),
        ("Marta Ruiz", "Reunión de seguimiento del proyecto Atlas", 2.0, false, false, true, "normal"),
        ("Equipo de Sistemas", "Mantenimiento programado del servidor Exchange", 5.0, true, false, false, "normal"),
        ("Carlos López", "RE: Propuesta comercial 2027", 27.0, false, true, false, "normal"),
        ("Recursos Humanos", "Calendario de vacaciones de Navidad", 50.0, true, false, false, "normal"),
        ("Sofía Navarro", "Informe mensual de ventas - noviembre", 130.0, true, true, true, "normal"),
        ("Pedro Sánchez", "Factura n.º 2026-118", 300.0, true, true, false, "normal"),
        ("Ana García", "Fotos de la cena de empresa", 800.0, true, true, false, "normal"),
    ];
    let mut msgs = vec![];
    for (i, (from, subj, hours, read, att, flag, imp)) in data.iter().enumerate() {
        let mut m = msg(&format!("m{i}"), "in", subj, from, "", now - (*hours * 3600.0) as i64);
        m.is_read = *read;
        m.flagged = *flag;
        m.has_attachments = *att;
        m.importance = imp.to_string();
        if !*att {
            m.attachments.clear();
        }
        m.cc = vec![Address { name: "Marta Ruiz".into(), email: "marta.ruiz@globex.es".into() }];
        m.body_html = format!(
            "<p>Hola Pedro,</p><p>Te escribo en relación con <b>{subj}</b>. Revisa los puntos marcados en \
             <span style='color:#C50F1F'>rojo</span> antes de la reunión del jueves.</p>\
             <ul><li>Cifras del primer trimestre</li><li>Calendario de entregas</li></ul><p>Un saludo,<br>{from}</p>"
        );
        let text = html::to_text(&m.body_html);
        msgs.push((m, text));
    }
    let cached: Vec<_> = msgs.iter().map(|(m, t)| (m.clone(), html::preview(t))).collect();
    cache.insert_messages(&cached).unwrap();
    ix.add(&msgs).unwrap();
    ix.commit().unwrap();
}

#[test]
fn pim_cache_events_contacts_tasks() {
    use crate::models::{CalEvent, Contact, PimFolder, TaskItem};
    let dir = tmpdir("pim");
    let c = Cache::open(&dir.join("c.sqlite")).unwrap();
    let pf = |id: &str, kind: &str| PimFolder { id: id.into(), kind: kind.into(), name: id.into(), is_default: true, parent_id: None };
    c.replace_pim_folders(&[pf("CAL", "calendar"), pf("CON", "contacts"), pf("TL", "tasks")]).unwrap();

    let ev = |id: &str, start: i64, details: bool| CalEvent {
        id: id.into(),
        changekey: "K1".into(),
        subject: format!("Reunión {id}"),
        start,
        end: start + 3600,
        body_html: if details { "<p>Detalles</p>".into() } else { String::new() },
        has_details: details,
        ..Default::default()
    };
    c.replace_events("CAL", 0, 100_000, &[ev("A", 1000, true), ev("B", 50_000, false)]).unwrap();
    // Nueva sincronización sin detalles: se conservan los del evento que no ha cambiado
    c.replace_events("CAL", 0, 100_000, &[ev("A", 1000, false)]).unwrap();
    let list = c.events(&["CAL".into()], 0, 100_000).unwrap();
    assert_eq!(list.len(), 1, "B ya no existe en el servidor");
    assert!(list[0].has_details && list[0].body_html == "<p>Detalles</p>");
    assert_eq!(list[0].calendar_id, "CAL");
    assert_eq!(c.events(&["CAL".into()], 5000, 9000).unwrap().len(), 0, "fuera del intervalo");
    assert_eq!(c.search_events("reunion", 10).unwrap().len(), 1, "sin acentos");

    let ct = Contact {
        id: "C1".into(),
        folder_id: "CON".into(),
        given_name: "Marta".into(),
        surname: "Ruiz".into(),
        emails: vec!["marta.ruiz@globex.es".into()],
        ..Default::default()
    };
    c.put_contacts(&[ct]).unwrap();
    assert_eq!(c.contacts("CON", "ruiz").unwrap()[0].best_name(), "Marta Ruiz");
    assert_eq!(c.contact_addresses("mar", 5).unwrap(), ["Marta Ruiz <marta.ruiz@globex.es>"]);
    assert!(c.contacts("CON", "pedro").unwrap().is_empty());

    c.put_tasks(&[TaskItem { id: "T1".into(), list_id: "TL".into(), subject: "Informe".into(), ..Default::default() }]).unwrap();
    assert_eq!(c.tasks("TL").unwrap().len(), 1);
    assert_eq!(c.pim_stats(), (1, 1, 1));

    // Al desaparecer una carpeta se borra su contenido
    c.replace_pim_folders(&[pf("CAL", "calendar")]).unwrap();
    assert_eq!(c.pim_stats(), (1, 0, 0));
    drop(c);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tantivy_search_prefix_accents_fields() {
    let dir = tmpdir("index");
    let ix = SearchIndex::open(&dir.join("ix")).unwrap();
    let a = msg("1", "in", "Revisión del presupuesto Q1", "Luis Martín", "", 200);
    let mut b = msg("2", "sent", "Vacaciones de Navidad", "Marta Ruiz", "", 100);
    b.attachments[0].name = "Turnos.pdf".into();
    ix.add(&[
        (a, "Te adjunto las cifras del primer trimestre".into()),
        (b, "Calendario del equipo para diciembre".into()),
    ])
    .unwrap();
    ix.commit().unwrap();
    assert_eq!(ix.search("revision", None, 10).unwrap(), vec!["1"]); // sin acento
    assert_eq!(ix.search("PRESUP", None, 10).unwrap(), vec!["1"]); // prefijo y mayúsculas
    assert_eq!(ix.search("calendario", None, 10).unwrap(), vec!["2"]); // cuerpo
    assert_eq!(ix.search("de:marta", None, 10).unwrap(), vec!["2"]); // campo remitente
    assert!(ix.search("de:luis navidad", None, 10).unwrap().is_empty()); // AND
    assert_eq!(ix.search("adjunto:turnos", None, 10).unwrap(), vec!["2"]); // nombre de adjunto
    assert!(ix.search("presupuesto", Some("sent"), 10).unwrap().is_empty()); // filtro de carpeta
    assert_eq!(ix.search("del", None, 10).unwrap(), vec!["1", "2"]); // ordenado por fecha desc
    // Direcciones completas, dominios y destinatarios
    assert_eq!(ix.search("marta.ruiz@globex.es", None, 10).unwrap(), vec!["2"]);
    assert_eq!(ix.search("luis.martin@globex.es", None, 10).unwrap(), vec!["1"], "sin acento en la dirección");
    assert_eq!(ix.search("@globex.es", None, 10).unwrap(), vec!["1", "2"], "dominio");
    assert_eq!(ix.search("para:pedro@globex.es", None, 10).unwrap(), vec!["1", "2"]);
    assert!(ix.search("de:pedro@globex.es", None, 10).unwrap().is_empty(), "pedro es destinatario, no remitente");
    // Frases exactas
    assert_eq!(ix.search("\"primer trimestre\"", None, 10).unwrap(), vec!["1"]);
    assert!(ix.search("\"trimestre primer\"", None, 10).unwrap().is_empty());
    // Intervalo de fechas y filtros combinados con texto
    let q = crate::models::SearchQuery { from: "Marta".into(), date_from: Some(150), ..Default::default() };
    assert_eq!(ix.search_parsed(&crate::search::parse(&q), 10).unwrap(), Some(vec![]));
    let q = crate::models::SearchQuery { text: "del".into(), date_from: Some(150), ..Default::default() };
    assert_eq!(ix.search_parsed(&crate::search::parse(&q), 10).unwrap(), Some(vec!["1".to_string()]));
    let q = crate::models::SearchQuery { unread: true, ..Default::default() };
    assert_eq!(ix.search_parsed(&crate::search::parse(&q), 10).unwrap(), None, "solo filtros: se resuelve en SQLite");
    ix.delete(&["1".into()]);
    ix.commit().unwrap();
    assert!(ix.search("revision", None, 10).unwrap().is_empty());
    drop(ix);
    let _ = std::fs::remove_dir_all(dir);
}

/// Conversaciones habituales y Autoagendar con una cuenta de prueba (solo caché).
#[test]
fn habitual_people_and_free_slots() {
    use crate::accounts::{AccountConfig, Store};
    use crate::state::{AccountRuntime, AppState};
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};
    let dir = tmpdir("habit");
    let store = Arc::new(Store::new(dir.clone()).unwrap());
    let book = Arc::new(crate::addressbook::AddressBook::open(&dir.join("addresses.sqlite")).unwrap());
    let cfg = AccountConfig {
        id: "a1".into(), kind: "ews".into(), email: "yo@empresa.test".into(), display_name: String::new(), username: String::new(),
        server: String::new(), ews_url: String::new(), auth_type: "NTLM".into(), verify_ssl: true, client_id: String::new(),
        tenant: String::new(), cache_months: 12, owner: String::new(), owner_email: String::new(), in_host: String::new(), in_port: 0, in_security: String::new(), smtp_host: String::new(), smtp_port: 0, smtp_security: String::new(),
    };
    let rt = AccountRuntime::open(&store, cfg, book.clone()).unwrap();
    let f = |id: &str, kind: &str| Folder { id: id.into(), parent_id: None, name: id.into(), kind: kind.into(), unread: 0, total: 0 };
    rt.cache.replace_folders(&[f("in", "inbox"), f("se", "sent"), f("ju", "junk")]).unwrap();
    let now = chrono::Utc::now().timestamp();
    let h = 3600;
    let me = Address { name: "Yo".into(), email: "yo@empresa.test".into() };
    let ana = Address { name: "Ana Cliente".into(), email: "ana@cliente.test".into() };
    let luis = Address { name: "Luis Prov".into(), email: "luis@prov.test".into() };
    let mk = |id: &str, folder: &str, subj: &str, from: &Address, to: &Address, ago: i64| {
        let mut m = msg(id, folder, subj, "x", "", now - ago);
        m.sender = from.clone();
        m.to = vec![to.clone()];
        m.attachments.clear();
        m.body_html = format!("<p>{subj}</p>");
        (m, subj.to_string())
    };
    let mut list = vec![
        // Ana: conversación en los dos sentidos; su último correo, de hace 3 días, sin contestar
        mk("a1", "in", "Presupuesto obra", &ana, &me, 20 * 24 * h),
        mk("a2", "se", "RE: Presupuesto obra", &me, &ana, 19 * 24 * h),
        mk("a3", "in", "RE: Presupuesto obra", &ana, &me, 18 * 24 * h),
        mk("a4", "se", "RE: Presupuesto obra", &me, &ana, 17 * 24 * h),
        mk("a5", "in", "¿Cuándo podéis venir?", &ana, &me, 3 * 24 * h),
        // Luis: el último es mío, de hace 8 días: espero su respuesta
        mk("l1", "in", "Pedido 12", &luis, &me, 30 * 24 * h),
        mk("l2", "se", "RE: Pedido 12", &me, &luis, 29 * 24 * h),
        mk("l3", "in", "RE: Pedido 12", &luis, &me, 28 * 24 * h),
        mk("l4", "se", "RE: Pedido 12", &me, &luis, 8 * 24 * h),
    ];
    // Solo me escribe (boletín): no es habitual. Ni lo que está en Correo no deseado
    for i in 0..6 {
        list.push(mk(&format!("n{i}"), "in", "Ofertas", &Address { name: "Tienda".into(), email: "ofertas@tienda.test".into() }, &me, i * 24 * h));
        list.push(mk(&format!("j{i}"), "ju", "Spam", &Address { name: "S".into(), email: "s@spam.test".into() }, &me, i * 24 * h));
    }
    rt.cache.insert_messages(&list).unwrap();
    let state = AppState { store, accounts: RwLock::new(HashMap::from([("a1".to_string(), rt.clone())])), order: RwLock::new(vec!["a1".into()]), book };

    let cfg = crate::habitual::HabitConfig::default();
    let people = crate::habitual::compute(&state, &cfg, now);
    let emails: Vec<_> = people.iter().map(|p| p.email.as_str()).collect();
    assert_eq!(emails.len(), 2, "{emails:?}");
    let ana_p = people.iter().find(|p| p.email == "ana@cliente.test").unwrap();
    assert_eq!(ana_p.alert, "reply");
    assert_eq!(ana_p.name, "Ana Cliente");
    assert_eq!((ana_p.received, ana_p.sent), (3, 2));
    assert_eq!(ana_p.threads[0].subject, "¿Cuándo podéis venir?");
    assert_eq!(ana_p.threads[1].state, "ok");
    assert_eq!(ana_p.threads[1].count, 4);
    let luis_p = people.iter().find(|p| p.email == "luis@prov.test").unwrap();
    assert_eq!(luis_p.alert, "wait");
    // Ignorar a Luis y añadir a mano a la tienda
    let cfg2 = crate::habitual::HabitConfig { ignored: vec!["luis@prov.test".into()], added: vec!["ofertas@tienda.test".into()], ..cfg.clone() };
    let p2 = crate::habitual::compute(&state, &cfg2, now);
    assert!(p2.iter().all(|p| p.email != "luis@prov.test"));
    assert!(p2.iter().any(|p| p.email == "ofertas@tienda.test" && p.manual));
    // Si ya le he respondido (desde Outlook o el móvil), ya no hay aviso
    let mut a5 = list[4].clone();
    a5.0.verb = 102;
    rt.cache.insert_messages(&[a5]).unwrap();
    let p3 = crate::habitual::compute(&state, &cfg, now);
    assert_eq!(p3.iter().find(|p| p.email == "ana@cliente.test").unwrap().alert, "");

    // Autoagendar: el calendario ocupado se respeta
    use crate::models::{CalEvent, PimFolder};
    rt.cache.replace_pim_folders(&[PimFolder { id: "CAL".into(), kind: "calendar".into(), name: "Calendario".into(), is_default: true, parent_id: None }]).unwrap();
    let sc = crate::schedule::ScheduleConfig { days: vec![1, 2, 3, 4, 5, 6, 7], ranges: vec![crate::schedule::Range { from: "00:00".into(), to: "23:59".into() }], notice_hours: 0, gap: 0, ..Default::default() };
    let first = crate::schedule::slots_for(&state, &sc, &Default::default(), 1);
    assert_eq!(first.len(), 1);
    let s = first[0].start;
    let busy = CalEvent { id: "E".into(), calendar_id: "CAL".into(), start: s, end: s + 3600, show_as: "busy".into(), ..Default::default() };
    rt.cache.replace_events("CAL", 0, now + 400 * 86400, &[busy]).unwrap();
    let again = crate::schedule::slots_for(&state, &sc, &Default::default(), 1);
    assert!(again[0].start >= s + 3600, "no propone la hora ocupada");
    drop(state);
    drop(rt);
    let _ = std::fs::remove_dir_all(dir);
}

/// Cuenta IMAP/POP3 contra un servidor de pruebas local (GreenMail:
/// `java -Dgreenmail.setup.test.all -Dgreenmail.users=pedro:secreto@example.com -jar greenmail-standalone.jar`).
#[cfg(test)]
fn internet_cfg(kind: &str, in_port: u16, in_sec: &str) -> crate::accounts::AccountConfig {
    crate::accounts::AccountConfig {
        id: format!("t{kind}"),
        kind: kind.into(),
        email: "pedro@example.com".into(),
        display_name: "Pedro Prueba".into(),
        username: "pedro".into(),
        server: String::new(),
        ews_url: String::new(),
        auth_type: String::new(),
        verify_ssl: false,
        client_id: String::new(),
        tenant: String::new(),
        cache_months: 12,
        owner: String::new(),
        owner_email: String::new(),
        in_host: "127.0.0.1".into(),
        in_port,
        in_security: in_sec.into(),
        smtp_host: "127.0.0.1".into(),
        smtp_port: 3465,
        smtp_security: "ssl".into(),
    }
}

#[tokio::test]
#[ignore]
async fn greenmail_imap_pop3_smtp() {
    use crate::backends::imap::ImapClient;
    use crate::backends::pop3::Pop3Client;
    use crate::models::{FileData, OutgoingMessage};
    let out = |subject: &str, mode: &str, rid: Option<String>| OutgoingMessage {
        subject: subject.into(),
        body_html: "<p>Hola <b>mundo</b> con eñe</p>".into(),
        to: vec!["pedro@example.com".into()],
        cc: vec![],
        bcc: vec![],
        attachments: vec![],
        importance: "high".into(),
        mode: mode.into(),
        reference_id: rid,
        send_at: None,
    };
    // IMAP sobre TLS directo (certificado autofirmado de GreenMail)
    let imap = ImapClient::new(internet_cfg("imap", 3993, "ssl"), "secreto".into(), None).unwrap();
    assert_eq!(imap.connect().await.unwrap(), "Pedro Prueba");
    let file = FileData { name: "notas.txt".into(), content_type: "text/plain".into(), data: b"contenido".to_vec(), content_id: None };
    imap.send(&out("Prueba IMAP ñ", "new", None), &[file]).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let folders = imap.list_folders().await.unwrap();
    println!("carpetas: {:?}", folders.iter().map(|f| (&f.id, &f.kind, f.total)).collect::<Vec<_>>());
    let st = imap.list_states("INBOX", None).await.unwrap();
    assert!(!st.is_empty(), "INBOX vacío");
    let ids: Vec<String> = st.iter().map(|s| s.id.clone()).collect();
    let items = imap.get_items(&ids, "INBOX").await.unwrap();
    let m = items.iter().find(|m| m.subject == "Prueba IMAP ñ").expect("mensaje enviado");
    assert_eq!(m.importance, "high");
    assert!(m.body_html.contains("eñe"));
    assert_eq!(m.attachments.len(), 1);
    assert_eq!(imap.get_attachment(&m.id, &m.attachments[0].id).await.unwrap(), b"contenido");
    imap.set_read(&[m.id.clone()], true).await.unwrap();
    imap.set_flag(&[m.id.clone()], true).await.unwrap();
    let st2 = imap.list_states("INBOX", None).await.unwrap();
    let s2 = st2.iter().find(|s| s.id == m.id).unwrap();
    assert!(s2.is_read && s2.flagged);
    // Responder: cita, In-Reply-To y \Answered
    imap.send(&out("Re: Prueba IMAP ñ", "reply", Some(m.id.clone())), &[]).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let s3 = imap.list_states("INBOX", None).await.unwrap();
    assert_eq!(s3.iter().find(|s| s.id == m.id).unwrap().verb, 102);
    let all = imap.get_items(&s3.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), "INBOX").await.unwrap();
    let reply = all.iter().find(|x| x.subject == "Re: Prueba IMAP ñ").expect("respuesta");
    assert!(reply.body_html.contains("mundo"), "la respuesta cita el original");
    let hdr = imap.headers(&reply.id).await.unwrap();
    assert!(hdr.contains("In-Reply-To"), "{hdr}");
    // Carpeta nueva con acentos, mover y eliminar
    let fname = format!("Facturación {}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let f = imap.create_folder(None, &fname).await.unwrap();
    imap.move_items(&[reply.id.clone()], &f).await.unwrap();
    let moved = imap.list_states(&f, None).await.unwrap();
    assert_eq!(moved.len(), 1);
    assert!(imap.list_folders().await.unwrap().iter().any(|x| x.name == fname));
    imap.delete(&[moved[0].id.clone()], true).await.unwrap();
    assert!(imap.list_states(&f, None).await.unwrap().is_empty());
    let found = imap.search("mundo", &["INBOX".to_string()]).await.unwrap();
    assert!(!found.is_empty());
    let older = imap.list_older("INBOX", None, 0, 10).await.unwrap();
    assert!(!older.is_empty());

    // POP3 con STARTTLS no está en GreenMail: TLS directo
    let dir = std::env::temp_dir().join(format!("mailc-pop-{}", uuid::Uuid::new_v4().simple()));
    let pop = Pop3Client::new(internet_cfg("pop3", 3995, "ssl"), "secreto".into(), dir).unwrap();
    pop.connect().await.unwrap();
    let ps = pop.list_states("INBOX", None).await.unwrap();
    assert!(!ps.is_empty(), "POP3 vacío");
    let pm = pop.get_items(&ps.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), "INBOX").await.unwrap();
    assert_eq!(pm.len(), ps.len());
    pop.set_read(&[ps[0].id.clone()], true).await.unwrap();
    assert!(pop.list_states("INBOX", None).await.unwrap().iter().find(|s| s.id == ps[0].id).unwrap().is_read);
    let before = ps.len();
    pop.delete(&[ps[0].id.clone()], false).await.unwrap();
    assert_eq!(pop.list_states("INBOX", None).await.unwrap().len(), before - 1);
    // Sin cifrar y con STARTTLS en SMTP (puerto 3025 de GreenMail no tiene STARTTLS: sin cifrar)
    let mut plain = internet_cfg("imap", 3143, "none");
    plain.smtp_port = 3025;
    plain.smtp_security = "none".into();
    let i2 = ImapClient::new(plain, "secreto".into(), None).unwrap();
    i2.connect().await.unwrap();
    i2.send(&out("Sin cifrar", "new", None), &[]).await.unwrap();
    // (GreenMail acepta cualquier contraseña: el rechazo no se puede probar con él)
}
