// Which lights are picked in the programmer. Local to this screen.

class Selection {
  ids = $state<string[]>([]);

  has(id: string) {
    return this.ids.includes(id);
  }

  toggle(id: string, add: boolean) {
    if (add) {
      this.ids = this.has(id) ? this.ids.filter((i) => i !== id) : [...this.ids, id];
    } else {
      this.ids = this.has(id) && this.ids.length === 1 ? [] : [id];
    }
  }

  set(ids: string[]) {
    this.ids = ids;
  }

  clear() {
    this.ids = [];
  }
}

export const selection = new Selection();
