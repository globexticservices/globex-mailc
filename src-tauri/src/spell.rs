//! Corrector ortográfico del editor de correo, con el corrector de Windows (ISpellChecker), en
//! español si el idioma está instalado. Todo se hace en este equipo: no se envía texto a ningún sitio.

type Res<T> = Result<T, String>;

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory, CORRECTIVE_ACTION_DELETE};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    thread_local! {
        static CHECKER: RefCell<Option<(ISpellChecker, String)>> = const { RefCell::new(None) };
    }

    fn strings(e: &IEnumString, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < max {
            let mut buf = [PWSTR::null()];
            let mut got = 0u32;
            let hr = unsafe { e.Next(&mut buf, Some(&mut got)) };
            if hr.is_err() || got == 0 || buf[0].is_null() {
                break;
            }
            out.push(unsafe { buf[0].to_string() }.unwrap_or_default());
            unsafe { CoTaskMemFree(Some(buf[0].0 as *const _)) };
        }
        out
    }

    fn create() -> windows::core::Result<(ISpellChecker, String)> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let f: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
            let langs = strings(&f.SupportedLanguages()?, 200);
            let lang = ["es-ES", "es-ES_tradnl", "es-MX", "es-US"]
                .iter()
                .map(|s| s.to_string())
                .find(|l| langs.iter().any(|x| x.eq_ignore_ascii_case(l)))
                .or_else(|| langs.iter().find(|l| l.to_ascii_lowercase().starts_with("es")).cloned())
                .or_else(|| langs.first().cloned())
                .unwrap_or_else(|| "en-US".into());
            let c = f.CreateSpellChecker(&HSTRING::from(lang.as_str()))?;
            Ok((c, lang))
        }
    }

    pub fn with<T>(f: impl FnOnce(&ISpellChecker) -> windows::core::Result<T>) -> super::Res<T> {
        CHECKER.with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                *slot = Some(create().map_err(|e| format!("Corrector ortográfico de Windows no disponible: {e}"))?);
            }
            f(&slot.as_ref().unwrap().0).map_err(|e| e.to_string())
        })
    }

    pub fn language() -> super::Res<String> {
        with(|_| Ok(()))?;
        Ok(CHECKER.with(|c| c.borrow().as_ref().map(|x| x.1.clone()).unwrap_or_default()))
    }

    /// Palabras mal escritas de la lista.
    pub fn check(words: &[String]) -> super::Res<Vec<String>> {
        with(|c| {
            let mut bad = Vec::new();
            for w in words {
                let errs = unsafe { c.Check(&HSTRING::from(w.as_str()))? };
                loop {
                    let mut e = None;
                    let hr = unsafe { errs.Next(&mut e) };
                    let Some(e) = e.filter(|_| hr.is_ok() && hr.0 == 0) else { break };
                    if unsafe { e.CorrectiveAction()? } != CORRECTIVE_ACTION_DELETE {
                        bad.push(w.clone());
                        break;
                    }
                }
            }
            Ok(bad)
        })
    }

    pub fn suggest(word: &str) -> super::Res<Vec<String>> {
        with(|c| Ok(strings(&unsafe { c.Suggest(&HSTRING::from(word))? }, 7)))
    }

    pub fn add(word: &str) -> super::Res<()> {
        with(|c| unsafe { c.Add(&HSTRING::from(word)) })
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn language() -> super::Res<String> {
        Err("El corrector ortográfico solo está disponible en Windows".into())
    }
    pub fn check(_: &[String]) -> super::Res<Vec<String>> {
        Ok(Vec::new())
    }
    pub fn suggest(_: &str) -> super::Res<Vec<String>> {
        Ok(Vec::new())
    }
    pub fn add(_: &str) -> super::Res<()> {
        Ok(())
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Idioma del corrector (p. ej. «es-ES»).
#[tauri::command]
pub async fn spell_language() -> Res<String> {
    blocking(imp::language).await
}

/// De una lista de palabras, devuelve las que están mal escritas.
#[tauri::command]
pub async fn spell_check(words: Vec<String>) -> Res<Vec<String>> {
    let words: Vec<String> = words.into_iter().take(5000).filter(|w| !w.is_empty() && w.chars().count() < 60).collect();
    blocking(move || imp::check(&words)).await
}

#[tauri::command]
pub async fn spell_suggest(word: String) -> Res<Vec<String>> {
    blocking(move || imp::suggest(&word)).await
}

/// Agrega la palabra al diccionario del usuario de Windows.
#[tauri::command]
pub async fn spell_add(word: String) -> Res<()> {
    blocking(move || imp::add(&word)).await
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn windows_spell_checker() {
        let lang = super::imp::language().expect("corrector");
        println!("idioma: {lang}");
        let bad = super::imp::check(&["casa".into(), "esccribir".into(), "Madrid".into(), "camión".into()]).unwrap();
        println!("mal: {bad:?}");
        println!("sugerencias: {:?}", super::imp::suggest("esccribir").unwrap());
        if lang.starts_with("es") {
            assert_eq!(bad, vec!["esccribir".to_string()]);
        }
    }
}