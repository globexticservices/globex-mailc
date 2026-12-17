// Actualización automática al arrancar:
//  1. GitHub (Releases del proyecto): si hay una versión más nueva, firmada por el proyecto, se
//     descarga, se instala y la aplicación se vuelve a abrir. Windows, macOS y Linux (AppImage).
//  2. Si GitHub no responde (sin Internet), la carpeta de red: se compara la versión instalada con
//     la del instalador publicado y, si es distinta, se instala sola (solo Windows).

// Ruta de red completa: funciona aunque el equipo no tenga la unidad Z: conectada (el programa
// prueba también la misma carpeta por Z:, y al revés, si se configuró con Z:)
const UPDATE_DEFAULT_PATH = '\\\\globex.local\\dfs\\GLOBEX\\TECNICO DPTO';
/** Página de descargas del proyecto en GitHub */
const GITHUB_RELEASES = 'https://github.com/globexticservices/globex-mailc/releases';
const updatePath = () => (prefs.updatePath || UPDATE_DEFAULT_PATH).trim();

/** Comprueba y, si hay versión nueva, actualiza. `manual`: desde Configuración (informa siempre). */
async function checkForUpdates(manual = false) {
  // 1. GitHub
  let gh = null, ghErr = '';
  try { gh = await invoke('gh_check_update'); } catch (e) { ghErr = String(e); }
  if (gh) {
    if (!gh.update) {
      if (manual) toast(`${gh.note} (instalada ${gh.current}${gh.available ? `, publicada ${gh.available}` : ''})`);
      return gh;
    }
    // Android y el paquete de Arch: se descarga la versión nueva con el navegador y se instala a mano
    if (IS_MOBILE || gh.download) {
      const how = IS_MOBILE
        ? 'Se descarga el archivo de instalación. Al terminar, tóquelo y confirme «Instalar»: se conservan sus cuentas y su correo.'
        : 'Se descarga el paquete. Al terminar, instálelo en una terminal con <code>sudo pacman -U ~/Descargas/Globex.MailC_arch.pkg.tar.zst</code> (o la carpeta donde se haya guardado) y vuelva a abrir el programa: se conservan sus cuentas y su correo.';
      const ok = await dialog('Versión nueva', `<p>Hay una versión nueva de Globex MailC: la ${esc(gh.available)} (tiene la ${esc(gh.current)}).</p>
        <p class="help">${how}</p>`,
        [{ label: 'Descargar', primary: true, value: true }, { label: 'Más tarde', value: false }], 420);
      if (ok) invoke('gh_apply_update').catch((e) => toast(String(e), true));
      return gh;
    }
    showUpdating(gh, 'GitHub');
    try {
      await invoke('gh_apply_update');
    } catch (e) {
      $('#updating')?.remove();
      toast(`No se pudo actualizar desde GitHub: ${e}`, true);
    }
    return gh;
  }
  // 2. Carpeta de red (sin Internet o GitHub no disponible). En el móvil no hay carpeta de red.
  if (IS_MOBILE) {
    if (manual) toast(ghErr || 'No se pudo consultar GitHub.', true);
    return null;
  }
  let info;
  try {
    info = await invoke('check_update', { source: updatePath() });
  } catch (e) {
    if (manual) toast(`${ghErr} ${e}`.trim(), true);
    return null;
  }
  if (!info.update) {
    if (manual) toast(info.available ? `${info.note} (instalada ${info.current}, publicada ${info.available})` : info.note);
    return info;
  }
  showUpdating(info, 'la carpeta de red');
  try {
    await invoke('apply_update', { file: info.file, version: info.available });
  } catch (e) {
    $('#updating')?.remove();
    toast(`No se pudo actualizar: ${e}`, true);
  }
  return info;
}

function showUpdating(info, from) {
  $('#updating')?.remove();
  document.body.insertAdjacentHTML('beforeend', `<div class="overlay" id="updating"><div class="dialog upd-box">
    <div class="upd-spin"></div>
    <div><b>Actualizando Globex MailC</b>
    <p>De la versión ${esc(info.current)} a la ${esc(info.available)}, desde ${esc(from)}. La aplicación se cerrará y se volverá a abrir sola en unos segundos.</p></div>
  </div></div>`);
}

function setupUpdates() {
  if (prefs.autoUpdate === false) return;
  // Un poco después de arrancar, para no retrasar la apertura
  setTimeout(() => checkForUpdates(false), 2500);
}
