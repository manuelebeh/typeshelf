// Long lists: only the rows that can be seen are in the page. All rows share one height.

export interface Source {
  count: number;
  /** HTML of the items `from` (included) to `to` (excluded). */
  items: (from: number, to: number) => string;
  /** Items per row for the width of the list. */
  columns: (width: number) => number;
  /** Space between two rows. */
  gap: number;
  /** Class of the element around everything, and of the one holding the items. */
  wrapClass: string;
  itemsClass: string;
  /** Markup above the items: the table header, which stays on screen. */
  head?: string;
}

/** Rows drawn beyond the visible ones, so that a scroll does not show a blank. */
const OVERSCAN = 6;
/** The list counts as scrolling until this long after the last scroll event. */
const REST_MS = 120;

/** The rows to draw for a viewport starting `top` pixels below the first row. */
export function visibleSpan(top: number, viewport: number, stride: number, rows: number, overscan = OVERSCAN) {
  const perScreen = Math.ceil(viewport / stride) + 1;
  // A position past the end (the list just got shorter) shows the last screen.
  const first = Math.max(0, Math.min(Math.floor(top / stride), rows - perScreen));
  return { start: Math.max(0, first - overscan), end: Math.min(rows, first + perScreen + overscan) };
}

export class VirtualList {
  private source: Source | null = null;
  private stride = 60;
  private cols = 1;
  private start = 0;
  private end = 0;
  private frame = 0;
  private rest = 0;
  /** Called each time rows were put in the page. */
  onDraw: (() => void) | null = null;

  /** `onRest` is called each time a scroll ends. */
  constructor(
    private scroller: HTMLElement,
    private onRest: () => void,
  ) {
    scroller.addEventListener("scroll", () => this.scrolled(), { passive: true });
    new ResizeObserver(() => {
      if (this.source && !this.fit()) this.cover();
    }).observe(scroller);
  }

  get active() {
    return !!this.source;
  }

  get columns() {
    return this.cols;
  }

  /** The list is being scrolled. */
  get moving() {
    return this.rest !== 0;
  }

  /** Replaces the content of the list, staying at the same scroll position. */
  show(source: Source) {
    const scroll = this.scroller.scrollTop;
    this.source = source;
    this.scroller.classList.add("virtual");
    this.scroller.innerHTML = `<div class="${source.wrapClass}">${source.head ?? ""}<div class="v-before"></div><div class="v-window ${source.itemsClass}"></div><div class="v-after"></div></div>`;
    this.cols = source.columns(this.part("window").clientWidth);
    this.columnStyle();
    this.draw(scroll);
    this.scroller.scrollTop = scroll;
  }

  /** The list shows something else now. */
  stop() {
    this.source = null;
    this.scroller.classList.remove("virtual");
  }

  /** The items changed in place (preview text or size): same first item, new row height. */
  redraw() {
    if (!this.source) return;
    this.anchored(() => this.draw(this.scroller.scrollTop));
  }

  /** Scrolls so that an item is on screen, even one that is not drawn yet. */
  reveal(index: number, block: "nearest" | "center") {
    if (!this.source) return;
    this.fit();
    const { scroller, stride } = this;
    const head = scroller.querySelector<HTMLElement>(".t-head")?.offsetHeight ?? 0;
    const top = this.origin() + Math.floor(index / this.cols) * stride;
    const view = scroller.clientHeight;
    let scroll = scroller.scrollTop;
    if (block === "center") scroll = top - (view - stride) / 2;
    else if (top - head < scroll) scroll = top - head;
    else if (top + stride > scroll + view) scroll = top + stride - view;
    else return;
    this.draw(scroll);
    scroller.scrollTop = scroll;
  }

  private part(name: "before" | "window" | "after") {
    return this.scroller.querySelector<HTMLElement>(`.v-${name}`)!;
  }

  /** Where the first row starts, in scroll coordinates. */
  private origin() {
    const { scroller } = this;
    return this.part("before").getBoundingClientRect().top - scroller.getBoundingClientRect().top - scroller.clientTop + scroller.scrollTop;
  }

  private rows() {
    return Math.ceil(this.source!.count / this.cols);
  }

  private columnStyle() {
    const win = this.part("window");
    // The script and the style sheet cannot disagree on the number of columns.
    if (this.source!.gap) win.style.gridTemplateColumns = `repeat(${this.cols}, minmax(0, 1fr))`;
  }

  /** Draws the rows around a scroll position, then again if the rows turn out another height. */
  private draw(scroll: number) {
    this.drawRows(scroll);
    this.onDraw?.();
  }

  private drawRows(scroll: number) {
    const source = this.source!;
    const [before, win, after] = [this.part("before"), this.part("window"), this.part("after")];
    const top = Math.max(0, scroll - this.origin());
    for (let pass = 0; pass < 2; pass++) {
      const { start, end } = visibleSpan(top, this.scroller.clientHeight, this.stride, this.rows());
      [this.start, this.end] = [start, end];
      win.innerHTML = source.items(start * this.cols, Math.min(source.count, end * this.cols));
      before.style.height = `${start * this.stride}px`;
      after.style.height = `${(this.rows() - end) * this.stride}px`;
      const height = (win.firstElementChild as HTMLElement | null)?.getBoundingClientRect().height;
      if (!height || Math.abs(height + source.gap - this.stride) < 0.5) return;
      this.stride = height + source.gap;
    }
    before.style.height = `${this.start * this.stride}px`;
    after.style.height = `${(this.rows() - this.end) * this.stride}px`;
  }

  /** Runs a change of layout while keeping the first visible item at the top. */
  private anchored(change: () => void) {
    const origin = this.origin();
    const offset = this.scroller.scrollTop - origin;
    if (offset <= 0) return change();
    const item = Math.floor(offset / this.stride) * this.cols;
    const part = (offset % this.stride) / this.stride;
    change();
    const scroll = origin + (Math.floor(item / this.cols) + part) * this.stride;
    this.draw(scroll);
    this.scroller.scrollTop = scroll;
  }

  /** Follows the width of the list. Returns whether the number of columns changed. */
  private fit(): boolean {
    const cols = this.source!.columns(this.part("window").clientWidth);
    if (cols === this.cols) return false;
    this.anchored(() => {
      this.cols = cols;
      this.columnStyle();
      this.draw(this.scroller.scrollTop);
    });
    return true;
  }

  /** Draws again once the visible rows leave the drawn ones. */
  private cover() {
    const top = Math.max(0, this.scroller.scrollTop - this.origin());
    const { start, end } = visibleSpan(top, this.scroller.clientHeight, this.stride, this.rows(), 0);
    if (start < this.start || end > this.end) this.draw(this.scroller.scrollTop);
  }

  private scrolled() {
    clearTimeout(this.rest);
    this.rest = window.setTimeout(() => {
      this.rest = 0;
      if (this.source) this.onRest();
    }, REST_MS);
    this.schedule();
  }

  private schedule() {
    if (!this.source || this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.source) this.cover();
    });
  }
}
