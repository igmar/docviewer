// Edit → External Renderers…: enable local programs for diagram kinds that
// need one (PlantUML, D2, …). Rust runs them (crates/app/src/tools.rs).
import { invoke } from '@tauri-apps/api/core';

interface ToolInfo {
  kind: string;
  label: string;
  enabled: boolean;
  command: string;
  default_command: string;
  found: string | null;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}, ...children: (Node | string)[]) {
  const e = document.createElement(tag);
  Object.assign(e, props);
  e.append(...children);
  return e;
}

export class ToolsDialog {
  constructor(private onSaved: (enabled: string[]) => void) {}

  async open() {
    const tools = await invoke<ToolInfo[]>('external_tools');
    document.getElementById('vw-tools')?.remove();
    const dialog = el('dialog', { id: 'vw-tools' });
    const rows = tools.map((t) => {
      const enabled = el('input', { type: 'checkbox', checked: t.enabled });
      const command = el('input', { type: 'text', value: t.command, placeholder: t.default_command || 'command (no default)', spellcheck: false });
      command.setAttribute('aria-label', `${t.label} command`);
      const status = el('span', {
        className: t.found ? 'vw-tools-found' : 'vw-tools-missing',
        textContent: t.found ? 'found' : (t.command || t.default_command) ? 'not found' : 'no command',
        title: t.found ?? '',
      });
      const row = el('tr', {}, el('td', {}, el('label', {}, enabled, ` ${t.label}`)), el('td', {}, command), el('td', {}, status));
      return { t, enabled, command, row };
    });
    const message = el('p', { className: 'vw-tools-message' });
    const save = el('button', { type: 'button', textContent: 'Save' });
    const cancel = el('button', { type: 'button', textContent: 'Cancel' });
    cancel.addEventListener('click', () => dialog.close());
    save.addEventListener('click', async () => {
      try {
        const enabled = await invoke<string[]>('save_external_tools', {
          tools: rows.map((r) => ({ kind: r.t.kind, enabled: r.enabled.checked, command: r.command.value })),
        });
        this.onSaved(enabled);
        dialog.close();
      } catch (e) {
        message.textContent = String(e);
      }
    });
    dialog.append(
      el('header', {},
        el('h2', { textContent: 'External renderers' }),
        el('p', {
          textContent:
            'These diagram kinds need a program installed on this computer. When enabled, docview runs it on the diagram ' +
            'source of every document you open: without a shell, in an empty scratch folder, with a minimal environment, ' +
            'PlantUML in its sandbox profile, and stopped after 30 seconds. Some tools can still read files or fetch URLs ' +
            'named in a diagram, so only enable what you need. Leave a command empty for the default shown; {in} and ' +
            '{out} stand for input and output files, otherwise the source goes to standard input and the SVG comes from ' +
            'standard output.',
        }),
      ),
      el('div', { className: 'vw-tools-scroll' }, el('table', {}, el('tbody', {}, ...rows.map((r) => r.row)))),
      message,
      el('footer', {}, cancel, save),
    );
    document.body.append(dialog);
    dialog.showModal();
  }
}
