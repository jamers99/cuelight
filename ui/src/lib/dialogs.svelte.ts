// In-app replacements for prompt() and confirm(), which look out of place
// and don't behave the same in every webview.

export interface DialogRequest {
  kind: 'ask' | 'confirm';
  title: string;
  body?: string;
  value?: string;
  placeholder?: string;
  ok: string;
  danger?: boolean;
  /** Cancel has the focus to start with, so a stray Enter or Space does nothing. */
  cancelFirst?: boolean;
  /** A checkbox under the text box, and whether it starts ticked. */
  check?: { label: string; value: boolean };
  resolve: (answer: string | null, checked: boolean) => void;
}

class Dialogs {
  current = $state<DialogRequest | null>(null);

  get open() {
    return this.current !== null;
  }

  /** Ask for a line of text. Null if cancelled or left empty. */
  ask(title: string, opts: { value?: string; placeholder?: string; ok?: string } = {}) {
    return new Promise<string | null>((resolve) => {
      this.#show({
        kind: 'ask',
        title,
        ok: opts.ok ?? 'OK',
        value: opts.value,
        placeholder: opts.placeholder,
        resolve,
      });
    });
  }

  /** Ask for a line of text with a checkbox under it. Null if cancelled or left empty. */
  askWithCheck(
    title: string,
    opts: { check: { label: string; value: boolean }; placeholder?: string; ok?: string },
  ) {
    return new Promise<{ text: string; checked: boolean } | null>((resolve) => {
      this.#show({
        kind: 'ask',
        title,
        ok: opts.ok ?? 'OK',
        placeholder: opts.placeholder,
        check: opts.check,
        resolve: (text, checked) => resolve(text === null ? null : { text, checked }),
      });
    });
  }

  confirm(title: string, opts: { body?: string; ok?: string; danger?: boolean; cancelFirst?: boolean } = {}) {
    return new Promise<boolean>((resolve) => {
      this.#show({
        kind: 'confirm',
        title,
        body: opts.body,
        ok: opts.ok ?? 'OK',
        danger: opts.danger,
        cancelFirst: opts.cancelFirst,
        resolve: (a) => resolve(a !== null),
      });
    });
  }

  #show(req: DialogRequest) {
    this.current?.resolve(null, false);
    this.current = req;
  }

  finish(answer: string | null, checked = false) {
    const req = this.current;
    this.current = null;
    if (!req) return;
    if (req.kind === 'ask') req.resolve(answer?.trim() ? answer.trim() : null, checked);
    else req.resolve(answer, checked);
  }
}

export const dialogs = new Dialogs();
