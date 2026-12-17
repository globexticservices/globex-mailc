// Carpetas: crear carpetas y subcarpetas (desde el panel de carpetas, el menú de la cuenta, el
// diálogo «Mover elementos» y las reglas). Se crean en el servidor, así que aparecen también en
// Outlook y en el móvil.

/**
 * Diálogo «Nueva carpeta». `parent`: carpeta en la que se propone crearla (vacío = nivel superior
 * del buzón). Devuelve el id de la carpeta creada, o null si se cancela.
 */
async function newFolderDialog(acc, parent) {
  const a = S.accounts.find((x) => x.id === acc);
  let created = null;
  const p = dialog('Nueva carpeta', `
    <div class="field"><label>Nombre de la carpeta</label><input type="text" id="nfName" placeholder="Por ejemplo: Clientes" autocomplete="off" spellcheck="false"></div>
    <div class="field"><label>Crearla dentro de</label><select id="nfParent">${folderSelectOptions(acc, parent || '', { none: `(Nivel superior de ${a?.label || a?.email || 'la cuenta'})` })}</select></div>
    <p class="hint">La carpeta se crea en el servidor: también aparecerá en Outlook, Outlook en la Web y el móvil.</p>`,
  [{ label: 'Crear', primary: true, onClick: async (close, btn, ov) => {
    const name = $('#nfName', ov).value.trim();
    const par = $('#nfParent', ov).value || null;
    if (!name) { $('#nfName', ov).focus(); return toast('Escriba el nombre de la carpeta.', true); }
    const dup = (S.folders[acc] || []).some((f) => (f.parent_id || null) === par && f.name.toLowerCase() === name.toLowerCase());
    if (dup) return toast(`Ya existe una carpeta llamada «${name}» en ese lugar.`, true);
    btn.disabled = true;
    try {
      created = await invoke('create_folder', { account: acc, parent: par, name });
    } catch (e) { btn.disabled = false; return toast(String(e).replace(/^Error: /, ''), true); }
    if (par) { expanded[par] = true; saveExpanded(); }
    await loadFolders(acc);
    toast(`Carpeta «${name}» creada.`);
    close(true);
  } }, { label: 'Cancelar', value: false }], 460);
  setTimeout(() => $('#nfName', $$('.overlay').pop())?.focus(), 30);
  await p.catch(() => {});
  return created;
}

// Exportación automática de las reglas: solo se avisa si falla
listen('rules-exported', ({ payload }) => {
  if (payload.error) toast(`No se pudo guardar la copia de las reglas: ${payload.error}`, true);
});
