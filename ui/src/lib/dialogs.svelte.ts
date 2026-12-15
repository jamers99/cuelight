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
  resolve: (answer: string | null) => void;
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

  confirm(title: string, opts: { body?: string; ok?: string; danger?: boolean } = {}) {
    return new Promise<boolean>((resolve) => {
      this.#show({
        kind: 'confirm',
        title,
        body: opts.body,
        ok: opts.ok ?? 'OK',
        danger: opts.danger,
        resolve: (a) => resolve(a !== null),
      });
    });
  }

  #show(req: DialogRequest) {
    this.current?.resolve(null);
    this.current = req;
  }

  finish(answer: string | null) {
    const req = this.current;
    this.current = null;
    if (!req) return;
    if (req.kind === 'ask') req.resolve(answer?.trim() ? answer.trim() : null);
    else req.resolve(answer);
  }
}

export const dialogs = new Dialogs();
